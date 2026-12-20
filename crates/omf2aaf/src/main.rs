use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
omf2aaf - convert OMF files to AAF

USAGE:
    omf2aaf [OPTIONS] <FILE.omf>...

Each input is written next to itself with an .aaf extension unless -o is given.

OPTIONS:
    -o, --output <PATH>   Output file (one input) or folder (several inputs)
    -f, --force           Overwrite existing AAF files
        --dump            Print the tracks and clips found in the OMF instead of converting
    -h, --help            Show this help
";

fn main() -> ExitCode {
    let mut inputs = Vec::new();
    let mut output: Option<PathBuf> = None;
    let mut force = false;
    let mut dump = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-o" | "--output" => output = args.next().map(PathBuf::from),
            "-f" | "--force" => force = true,
            "--dump" => dump = true,
            _ => inputs.push(PathBuf::from(a)),
        }
    }
    if inputs.is_empty() {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    }
    let mut failed = 0;
    for input in &inputs {
        if dump {
            match omf2aaf::read_any(input) {
                Ok(p) => print!("{}", omf2aaf::describe(&p)),
                Err(e) => {
                    eprintln!("{}: {e}", input.display());
                    failed += 1;
                }
            }
            continue;
        }
        let out = match &output {
            Some(o) if inputs.len() > 1 || o.is_dir() => {
                o.join(input.file_name().unwrap()).with_extension("aaf")
            }
            Some(o) => o.clone(),
            None => omf2aaf::default_output(input),
        };
        if out.exists() && !force {
            eprintln!("{}: {} already exists (use --force to overwrite)", input.display(), out.display());
            failed += 1;
            continue;
        }
        match omf2aaf::convert_file(input, &out) {
            Ok(r) => {
                println!(
                    "{} -> {}\n  sequence \"{}\": {} audio tracks, {} clips, {} fades, {} clip gain changes, {} embedded / {} external / {} missing audio files",
                    input.display(), out.display(), r.sequence, r.tracks, r.clips, r.fades, r.gain_changes,
                    r.embedded_files, r.external_files, r.missing_files
                );
                for w in &r.warnings {
                    println!("  note: {w}");
                }
            }
            Err(e) => {
                eprintln!("{}: {e}", input.display());
                failed += 1;
            }
        }
    }
    if failed > 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
