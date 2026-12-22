//! Copies a sample and serves it for 20 seconds, for testing a paste by hand or by script.
fn main() -> anyhow::Result<()> {
    let mut clipboard = rich_clipboard::RichClipboard::new()?;
    clipboard.set("<ol><li><b>Fim do dia:</b> antiga</li></ol>".into(), "antiga".into())?;
    clipboard.set("<ol><li><b>Fim do dia:</b> ação ✅</li></ol>".into(), "Fim do dia: ação ✅".into())?;
    std::thread::sleep(std::time::Duration::from_secs(20));
    Ok(())
}
