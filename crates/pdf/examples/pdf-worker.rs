#![windows_subsystem = "windows"]
//! Der PDF-Prozess für die Tests. Mit `probe` statt einer DLL versucht er stattdessen auszubrechen.
fn main() {
    let args: Vec<String> = std::env::args().skip(2).collect();
    if args.get(2).is_some_and(|a| a.contains("probe")) {
        let mut got = 0;
        let mut tries = |bit: i32, yes: bool| if yes { got |= 1 << bit };
        tries(0, std::net::TcpStream::connect_timeout(&([1, 1, 1, 1], 443).into(), std::time::Duration::from_secs(3)).is_ok());
        tries(1, std::fs::read_dir("C:\\Users").is_ok_and(|d| d.flatten().any(|e| std::fs::read_dir(e.path().join("Documents")).is_ok_and(|mut d| d.next().is_some()))));
        tries(2, std::process::Command::new("C:\\Windows\\System32\\whoami.exe").spawn().is_ok());
        tries(3, std::fs::write("C:\\Users\\Public\\pellucid-probe.txt", b"x").is_ok());
        tries(4, std::env::vars().any(|(k, _)| k.eq_ignore_ascii_case("USERPROFILE")));
        std::process::exit(100 + got);
    }
    pellucid_pdf::worker::run(&args);
}
