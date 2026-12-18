use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
use std::net::Ipv4Addr;

fn ethernet_interface(name: &str) -> bool {
    name.strip_prefix("en")
        .is_some_and(|index| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
}

fn lan_interfaces<'a>(route: &'a str, active: &'a str) -> impl Iterator<Item = &'a str> {
    let primary = route
        .lines()
        .find_map(|line| line.trim().strip_prefix("interface:"))
        .map(str::trim)
        .filter(|name| ethernet_interface(name));
    // The default route can use a VPN. Active en* interfaces are also tried,
    // including when the Mac is on a LAN without a default gateway.
    primary.into_iter().chain(
        active
            .split_whitespace()
            .filter(move |name| ethernet_interface(name) && Some(*name) != primary),
    )
}

#[cfg(target_os = "macos")]
pub(super) async fn lan_address() -> Option<Ipv4Addr> {
    let (route, active) = tokio::join!(
        super::command_bytes("/sbin/route", &["-n", "get", "default"]),
        super::command_bytes("/sbin/ifconfig", &["-l", "-u"]),
    );
    let route = String::from_utf8_lossy(route.as_deref().unwrap_or_default());
    let active = String::from_utf8_lossy(active.as_deref().unwrap_or_default());
    for interface in lan_interfaces(&route, &active).take(4) {
        let address = super::command_bytes("/usr/sbin/ipconfig", &["getifaddr", interface]).await;
        if let Some(address) = address
            .as_deref()
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|text| text.trim().parse::<Ipv4Addr>().ok())
            .filter(Ipv4Addr::is_private)
        {
            return Some(address);
        }
    }
    None
}

pub(super) fn tailscale_programs(home: Option<&Path>) -> Vec<PathBuf> {
    let bundle = "Applications/Tailscale.app/Contents/MacOS/Tailscale";
    let mut paths = vec![
        PathBuf::from("tailscale"),
        Path::new("/").join(bundle),
        PathBuf::from("/opt/homebrew/bin/tailscale"),
        PathBuf::from("/usr/local/bin/tailscale"),
    ];
    if let Some(home) = home.filter(|path| path.is_absolute()) {
        paths.push(home.join(bundle));
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_prefers_the_default_physical_interface_once() {
        let route = "   route to: default\n  interface: en5\n";
        let active = "lo0 en0 en5 utun0 awdl0 bridge0";
        assert_eq!(
            lan_interfaces(route, active).collect::<Vec<_>>(),
            ["en5", "en0"]
        );
    }

    #[test]
    fn lan_falls_back_to_active_interfaces_with_a_vpn_or_no_gateway() {
        let active = "lo0 utun1 awdl0 en0 en9";
        for route in ["  interface: utun1", ""] {
            assert_eq!(
                lan_interfaces(route, active).collect::<Vec<_>>(),
                ["en0", "en9"]
            );
        }
        assert!(lan_interfaces("", "lo0 utun1 en awdl0").next().is_none());
    }

    #[test]
    fn bundled_tailscale_does_not_require_the_launchers_path() {
        let paths = tailscale_programs(Some(Path::new("/Users/example")));
        assert!(paths.contains(&PathBuf::from(
            "/Applications/Tailscale.app/Contents/MacOS/Tailscale"
        )));
        assert!(paths.contains(&PathBuf::from(
            "/Users/example/Applications/Tailscale.app/Contents/MacOS/Tailscale"
        )));
        assert!(paths.contains(&PathBuf::from("/opt/homebrew/bin/tailscale")));
    }
}
