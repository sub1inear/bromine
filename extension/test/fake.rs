use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;
use std::{env, fs, io, process, thread};

const FOREVER: Duration = Duration::from_secs(600);

fn reply(directory: &Path, args: &[String]) -> Option<String> {
    (0..=args.len()).rev().find_map(|count| {
        let name: String = args[..count].join("_");
        let safe = |c: char| c.is_ascii_alphanumeric() || "_-.".contains(c);
        if !name.chars().all(safe) {
            return None;
        }
        fs::read_to_string(directory.join(format!("reply_{name}.txt"))).ok()
    })
}

fn main() {
    let directory = env::var_os("BROMINE_FAKE").expect("BROMINE_FAKE is not set");
    let directory = Path::new(&directory);
    let args: Vec<String> = env::args().skip(1).filter(|arg| arg != "--json").collect();
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join("calls.txt"))
        .and_then(|mut file| file.write_all(format!("{}\n", args.join("\t")).as_bytes()))
        .unwrap();
    let mut stdout = io::stdout();
    for line in reply(directory, &args).unwrap_or_default().lines() {
        match line.split_once(' ').unwrap_or((line, "")) {
            ("@exit", code) => process::exit(code.parse().unwrap()),
            ("@hang", _) => thread::sleep(FOREVER),
            ("@input", file) => {
                let mut input = io::stdin();
                let mut buffer = [0; 1024];
                while let Ok(count @ 1..) = input.read(&mut buffer) {
                    fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(directory.join(file))
                        .and_then(|mut file| file.write_all(&buffer[..count]))
                        .unwrap();
                }
            }
            _ => {
                writeln!(stdout, "{line}").unwrap();
                stdout.flush().unwrap();
            }
        }
    }
}
