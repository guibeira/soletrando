use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, stream};
use zbus::zvariant::OwnedObjectPath;
use zbus::{Connection, Proxy};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const TEXT: &str = "org.a11y.atspi.Text";
const EDITABLE_TEXT: &str = "org.a11y.atspi.EditableText";
const FOCUSED_EDITABLE: u32 = (1 << 12) | (1 << 7);
const MATCH_ALL: i32 = 1;
const CANONICAL_ORDER: u32 = 1;
type Accessible = (String, OwnedObjectPath);

pub(super) async fn insert(text: &str) -> Result<()> {
    let desktop = Connection::session().await?;
    let bus = Proxy::new(&desktop, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus").await?;
    let address: String = bus.call("GetAddress", &()).await?;
    let connection = zbus::connection::Builder::address(address.as_str())?
        .build()
        .await?;
    let registry = Proxy::new(
        &connection,
        "org.a11y.atspi.Registry",
        "/org/a11y/atspi/accessible/root",
        ACCESSIBLE,
    )
    .await?;
    let applications: Vec<Accessible> = registry.call("GetChildren", &()).await?;
    let targets = stream::iter(applications)
        .map(|app| async {
            tokio::time::timeout(Duration::from_millis(260), focused_in(&connection, app))
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default()
        })
        .buffer_unordered(10)
        .collect::<Vec<_>>()
        .await;
    let mut targets = targets.into_iter().flatten();
    let (owner, path) = targets
        .next()
        .context("No compatible text field has keyboard focus")?;
    ensure!(
        targets.next().is_none(),
        "More than one text field reports keyboard focus"
    );
    let accessible = Proxy::new(&connection, owner.as_str(), path.as_str(), ACCESSIBLE).await?;
    let field = Proxy::new(&connection, owner.as_str(), path.as_str(), TEXT).await?;
    let offset: i32 = field.get_property("CaretOffset").await?;
    ensure!(offset >= 0, "The field did not report a text cursor");
    let editable = Proxy::new(&connection, owner.as_str(), path.as_str(), EDITABLE_TEXT).await?;
    let states: Vec<u32> = accessible.call("GetState", &()).await?;
    ensure!(
        states
            .first()
            .is_some_and(|state| (state & FOCUSED_EDITABLE) == FOCUSED_EDITABLE),
        "The text field lost keyboard focus"
    );
    let inserted: bool = editable
        .call("InsertText", &(offset, text, i32::try_from(text.len())?))
        .await?;
    ensure!(inserted, "The focused field rejected the transcription");
    let end = offset.saturating_add(i32::try_from(text.chars().count())?);
    let _ = field.call::<_, _, bool>("SetCaretOffset", &(end,)).await;
    Ok(())
}

async fn focused_in(connection: &Connection, app: Accessible) -> Result<Vec<Accessible>> {
    if let Ok(matches) = collection_matches(connection, &app).await {
        return Ok(matches);
    }
    // GTK exposes accessible windows below the application root, which may
    // have no Collection interface. Inspect only the active window's tree.
    let root = Proxy::new(connection, app.0.as_str(), app.1.as_str(), ACCESSIBLE).await?;
    let windows: Vec<Accessible> = root.call("GetChildren", &()).await?;
    let mut pending = VecDeque::new();
    for (owner, path) in windows {
        let window = Proxy::new(connection, owner.as_str(), path.as_str(), ACCESSIBLE).await?;
        let states: Vec<u32> = window.call("GetState", &()).await?;
        const ACTIVE: u32 = 1 << 1;
        if states.first().is_some_and(|state| state & ACTIVE != 0) {
            let children: Vec<Accessible> = window.call("GetChildren", &()).await?;
            pending.extend(children);
        }
    }
    let mut targets = Vec::new();
    for _ in 0..96 {
        let Some((owner, path)) = pending.pop_front() else {
            break;
        };
        let widget = Proxy::new(connection, owner.as_str(), path.as_str(), ACCESSIBLE).await?;
        let states: Vec<u32> = widget.call("GetState", &()).await?;
        if states
            .first()
            .is_some_and(|state| (state & FOCUSED_EDITABLE) == FOCUSED_EDITABLE)
        {
            let interfaces: Vec<String> = widget.call("GetInterfaces", &()).await?;
            if interfaces
                .iter()
                .any(|interface| interface == EDITABLE_TEXT)
            {
                targets.push((owner, path));
                continue;
            }
        }
        let children: Vec<Accessible> = widget.call("GetChildren", &()).await?;
        pending.extend(children);
    }
    Ok(targets)
}

async fn collection_matches(
    connection: &Connection,
    (owner, path): &Accessible,
) -> Result<Vec<Accessible>> {
    let collection = Proxy::new(
        connection,
        owner.as_str(),
        path.as_str(),
        "org.a11y.atspi.Collection",
    )
    .await?;
    let rule = (
        vec![FOCUSED_EDITABLE as i32, 0],
        MATCH_ALL,
        HashMap::<&str, &str>::new(),
        MATCH_ALL,
        vec![0_i32; 4],
        MATCH_ALL,
        vec!["Text", "EditableText"],
        MATCH_ALL,
        false,
    );
    Ok(collection
        .call("GetMatches", &(rule, CANONICAL_ORDER, 2_i32, true))
        .await?)
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires an isolated accessible desktop with a focused text field"]
async fn insert_without_an_input_method() -> Result<()> {
    crate::typing::insert("Olá, coração!").await
}
