#![windows_subsystem = "windows"]
//! Wiggle the mouse, and your own actions appear around it.
mod acts;
mod app;
mod card;
mod clip;
mod field;
mod install;
mod look;
mod mcp;
mod panel;
mod ring;
mod select;
mod shot;
mod sys;
mod ui;
mod win;

use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};

const HELP: &str = "wiggle                start it; it waits for you to wiggle the mouse
wiggle open           open the ring at the pointer
wiggle gallery        what was captured
wiggle settings       actions and settings
wiggle run <action>   run one action, by the name of its file
wiggle list           all actions
wiggle pause          stop or go on watching the mouse
wiggle quit
wiggle mcp            for agents: serve the captures over standard input and output
wiggle --install      copy it to your programs, and start it with Windows
wiggle --uninstall";

fn main() {
    // What Windows loads later on comes from Windows too; build.rs sees to what is loaded at the start.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    // Answers go to the terminal it was typed in.
    if !words.is_empty() {
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    if matches!(words[..], ["mcp" | "--install" | "--uninstall", ..]) {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    }
    let say = |r: Result<String, String>| match r {
        Ok(t) => println!("{t}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    match words[..] {
        [] => {
            // The second one shows that the first is there.
            if !win::tell("settings") {
                if let Err(e) = win::run() {
                    win::failed(&format!("Wiggle cannot start.\n\n{e}"));
                    std::process::exit(1);
                }
            }
        }
        ["mcp"] => mcp::serve(),
        ["--install"] => {
            win::tell("quit");
            say(install::install());
        }
        ["--uninstall"] => {
            win::tell("quit");
            say(install::uninstall());
        }
        ["list"] => say(wiggle_core::Home::open(sys::base()).map_err(|e| e.to_string()).map(|h| {
            let good = h.actions.iter().map(|a| format!("{:<16}{}{}", a.id, a.name, if h.hidden(&a.id) { " (off)" } else { "" }));
            good.chain(h.broken.iter().map(|b| format!("{}: {}", b.file.display(), b.why))).collect::<Vec<_>>().join("\n")
        })),
        ["run", id] => tell(&format!("run:{id}")),
        [c @ ("open" | "gallery" | "settings" | "pause" | "quit")] => tell(c),
        ["--draw-icon", to] => say(ui::draw_icon(to).map(|_| to.to_string()).map_err(|e| e.to_string())),
        _ => println!("{HELP}"),
    }
}
fn tell(c: &str) {
    if !win::tell(c) {
        eprintln!("Wiggle is not running.");
        std::process::exit(1);
    }
}
