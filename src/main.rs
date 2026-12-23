mod app;
mod clash;
mod connectivity;
mod proxy;
mod session;
mod settings;
mod traffic;
mod tray;
mod ui;
mod window;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mode = args.next();
    let _guard = if matches!(mode.as_deref(), None | Some("--console")) {
        let Some(lock) = settings::acquire(&settings::directory()?)? else {
            eprintln!("StatusClash is already running.");
            return Ok(());
        };
        Some(lock)
    } else {
        None
    };
    match mode.as_deref() {
        None => {
            // Explorer gives console binaries their own terminal. Detach only when it is ours.
            use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
            let mut pid = 0;
            // SAFETY: pid is writable for one process ID.
            unsafe {
                if GetConsoleProcessList(&mut pid, 1) == 1 {
                    FreeConsole();
                }
            }
            ui::launch()?
        }
        Some("--console") => app::run(None, None)?,
        Some("--seconds") => {
            let seconds = args
                .next()
                .and_then(|n| n.parse::<u32>().ok())
                .filter(|n| *n > 0)
                .ok_or("expected positive seconds")?;
            app::run(Some(seconds), None)?;
        }
        _ => return Err("usage: statusClash [--console | --seconds N]".into()),
    }
    Ok(())
}
#[cfg(test)]
mod tests;
