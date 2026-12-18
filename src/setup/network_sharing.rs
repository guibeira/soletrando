#[cfg(target_os = "linux")]
use std::path::Path;
use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

use reqwest::{Client, StatusCode, header};
use serde::Deserialize;
use url::Url;

#[cfg(any(target_os = "macos", test))]
mod macos;
#[cfg(target_os = "macos")]
use macos::lan_address;

const COMMAND_TIMEOUT: Duration = Duration::from_millis(900);
const PROBE_TIMEOUT: Duration = Duration::from_millis(800);

#[derive(Clone, Copy)]
pub(super) enum Network {
    Lan,
    Tailscale,
}

pub(super) struct Address {
    pub network: Network,
    pub endpoint: Url,
}

pub(super) struct Scan {
    pub origin: Url,
    pub results: Option<Vec<Address>>,
}

#[cfg(target_os = "linux")]
#[derive(Deserialize)]
struct Route {
    dev: Option<String>,
    gateway: Option<Ipv4Addr>,
    prefsrc: Option<Ipv4Addr>,
    #[serde(default)]
    metric: u32,
}

#[cfg(target_os = "linux")]
#[derive(Deserialize)]
struct Interface {
    ifname: String,
    addr_info: Vec<InterfaceAddress>,
}

#[cfg(target_os = "linux")]
#[derive(Deserialize)]
struct InterfaceAddress {
    local: Ipv4Addr,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TailscaleStatus {
    backend_state: String,
    #[serde(rename = "TailscaleIPs")]
    addresses: Option<Vec<IpAddr>>,
}

async fn stdout(mut command: tokio::process::Command) -> Option<Vec<u8>> {
    let result = tokio::time::timeout(COMMAND_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    result.status.success().then_some(result.stdout)
}

async fn command_bytes(program: &str, args: &[&str]) -> Option<Vec<u8>> {
    let mut command = crate::process::managed(program);
    command.args(args);
    stdout(command).await
}

#[cfg(target_os = "linux")]
async fn output<T: serde::de::DeserializeOwned>(program: &str, args: &[&str]) -> Option<T> {
    serde_json::from_slice(&command_bytes(program, args).await?).ok()
}

#[cfg(target_os = "linux")]
async fn lan_address() -> Option<Ipv4Addr> {
    let mut routes = output::<Vec<Route>>(
        "ip",
        &["-j", "-4", "route", "show", "table", "main", "default"],
    )
    .await
    .unwrap_or_default();
    routes.sort_by_key(|route| route.metric);
    // Use the source address selected for the LAN gateway, even with an exit VPN.
    for route in routes.into_iter().take(3) {
        let (Some(device), Some(gateway)) = (route.dev, route.gateway.filter(Ipv4Addr::is_private))
        else {
            continue;
        };
        let gateway = gateway.to_string();
        let selected = output::<Vec<Route>>(
            "ip",
            &["-j", "-4", "route", "get", &gateway, "oif", &device],
        )
        .await
        .unwrap_or_default();
        if let Some(address) = selected
            .into_iter()
            .filter_map(|route| route.prefsrc)
            .find(Ipv4Addr::is_private)
        {
            return Some(address);
        }
    }
    // A directly connected LAN can have no default gateway. Exclude container bridges.
    let links = output::<Vec<Interface>>(
        "ip",
        &["-j", "-4", "address", "show", "up", "scope", "global"],
    )
    .await?;
    links
        .into_iter()
        .filter(|link| {
            Path::new("/sys/class/net")
                .join(&link.ifname)
                .join("device")
                .exists()
        })
        .flat_map(|link| link.addr_info)
        .map(|info| info.local)
        .find(Ipv4Addr::is_private)
}

fn active_tailscale_ipv4(status: TailscaleStatus) -> Option<Ipv4Addr> {
    if status.backend_state != "Running" {
        return None;
    }
    status.addresses?.into_iter().find_map(|ip| match ip {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    })
}

async fn tailscale_address() -> Option<Ipv4Addr> {
    #[cfg(target_os = "linux")]
    let programs = [std::path::PathBuf::from("tailscale")];
    #[cfg(target_os = "macos")]
    let programs = macos::tailscale_programs(
        std::env::var_os("HOME")
            .as_deref()
            .map(std::path::Path::new),
    );
    for program in programs {
        let mut command = crate::process::managed(program);
        command.args(["status", "--json", "--peers=false"]);
        // The bundled executable must not open the GUI from a Finder launch.
        #[cfg(target_os = "macos")]
        command.env("TAILSCALE_BE_CLI", "1");
        if let Some(ip) = stdout(command)
            .await
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .and_then(active_tailscale_ipv4)
        {
            return Some(ip);
        }
    }
    None
}

async fn websocket_accepts(client: &Client, endpoint: &Url) -> bool {
    let mut target = endpoint.clone();
    let scheme = match target.scheme() {
        "ws" => "http",
        "wss" => "https",
        _ => return false,
    };
    if target.set_scheme(scheme).is_err() {
        return false;
    }
    client
        .get(target)
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ==")
        .header("Sec-WebSocket-Version", "13")
        .send()
        .await
        .is_ok_and(|response| {
            response.status() == StatusCode::SWITCHING_PROTOCOLS
                && response
                    .headers()
                    .get("Sec-WebSocket-Accept")
                    .is_some_and(|value| value == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")
        })
}

fn probe_client() -> Result<Client, reqwest::Error> {
    Client::builder()
        .timeout(PROBE_TIMEOUT)
        .http1_only()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
}

pub(super) async fn discover(origin: Url) -> Vec<Address> {
    let Ok(client) = probe_client() else {
        return Vec::new();
    };
    let (lan, tailscale) = tokio::join!(lan_address(), tailscale_address());
    let candidates = [
        (Network::Lan, lan),
        (Network::Tailscale, tailscale.filter(|ip| Some(*ip) != lan)),
    ];
    futures_util::future::join_all(candidates.into_iter().map(|(network, ip)| {
        let client = &client;
        let origin = &origin;
        async move {
            let mut endpoint = origin.clone();
            endpoint.set_host(Some(&ip?.to_string())).ok()?;
            websocket_accepts(client, &endpoint)
                .await
                .then_some(Address { network, endpoint })
        }
    }))
    .await
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn tailscale_requires_running_state_with_ipv4() {
        let json = |state| {
            format!(
                r#"{{"BackendState":"{state}","TailscaleIPs":["fd7a:115c:a1e0::1","100.64.0.12"]}}"#
            )
        };
        assert_eq!(
            active_tailscale_ipv4(serde_json::from_str(&json("Running")).unwrap()),
            Some(Ipv4Addr::new(100, 64, 0, 12))
        );
        assert_eq!(
            active_tailscale_ipv4(serde_json::from_str(&json("Stopped")).unwrap()),
            None
        );
    }

    #[tokio::test]
    async fn only_a_websocket_upgrade_is_accepted() {
        for (response, expected) in [
            (
                "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n",
                true,
            ),
            ("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n", false),
        ] {
            let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .await
                .unwrap();
            let endpoint =
                Url::parse(&format!("ws://{}/", listener.local_addr().unwrap())).unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(stream.read_u8().await.unwrap());
                }
                assert!(
                    String::from_utf8_lossy(&request)
                        .to_lowercase()
                        .contains("upgrade: websocket")
                );
                stream.write_all(response.as_bytes()).await.unwrap();
            });
            assert_eq!(
                websocket_accepts(&probe_client().unwrap(), &endpoint).await,
                expected
            );
            tokio::time::timeout(Duration::from_secs(2), server)
                .await
                .unwrap()
                .unwrap();
        }
    }
}
