#[cfg(target_os = "windows")]
use crate::windows::insert_text as windows_insert_text;

#[cfg(target_os = "linux")]
mod accessibility;
#[cfg(target_os = "linux")]
mod ibus;

pub(crate) async fn insert(text: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        windows_insert_text(text)?;
        return Ok(());
    }
    
    #[cfg(target_os = "linux")]
    {
        use anyhow::Context;

        let ibus_error = match ibus::insert(text).await {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        return accessibility::insert(text)
            .await
            .with_context(|| format!("IBus could not insert text. {ibus_error:#}"))
            .context("Cannot reach the focused text field");
    }

    #[cfg(target_os = "macos")]
    crate::macos::type_text(text)
}
