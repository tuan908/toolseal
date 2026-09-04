use std::{env, error::Error, fs, io, process};

use toolseal::{
    CatalogDiff, ToolSealLock, create_lock, diff_catalogs, fingerprint_tools, parse_catalog,
    parse_lock, verify_lock,
};

fn main() {
    match run() {
        Ok(code) => process::exit(code),
        Err(error) => {
            eprintln!("error: {error}");
            process::exit(1);
        }
    }
}

fn run() -> Result<i32, Box<dyn Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let Some(command) = args.first().map(String::as_str) else {
        print_usage();
        return Ok(1);
    };

    match command {
        "inspect" => inspect(&args[1..]),
        "lock" => lock(&args[1..]),
        "verify" => verify(&args[1..]),
        "diff" => diff(&args[1..]),
        "version" | "--version" | "-V" => {
            println!("toolseal {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        "help" | "--help" | "-h" => {
            print_usage();
            Ok(0)
        }
        unknown => Err(invalid_input(format!("unknown command: {unknown}")).into()),
    }
}

fn inspect(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let path = required_catalog_path(args, "inspect")?;
    reject_extra_args(args, 1, "inspect")?;
    let tools = read_catalog(path)?;
    let fingerprint = fingerprint_tools(&tools)?;

    println!("Format:      {}", fingerprint.format);
    println!("Tools:       {}", fingerprint.tool_count);
    println!("Fingerprint: {}", fingerprint.prefixed_digest());
    Ok(0)
}

fn lock(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let path = required_catalog_path(args, "lock")?;
    let output = option_value(args, "--output")?.unwrap_or("toolseal.lock");
    reject_known_options_only(args, 1, &["--output"])?;

    let tools = read_catalog(path)?;
    let lock = create_lock(&tools)?;
    write_lock(output, &lock)?;

    println!("✓ Locked {} declared capabilities", lock.tool_count);
    println!("Created: {output}");
    println!("Fingerprint: {}", lock.fingerprint);
    Ok(0)
}

fn verify(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let path = required_catalog_path(args, "verify")?;
    let expected = option_value(args, "--expected")?;
    let lock_path = option_value(args, "--lock")?;
    reject_known_options_only(args, 1, &["--expected", "--lock"])?;

    if expected.is_some() && lock_path.is_some() {
        return Err(invalid_input("verify accepts either --expected or --lock, not both").into());
    }

    let tools = read_catalog(path)?;
    if let Some(expected) = expected {
        let observed = fingerprint_tools(&tools)?.prefixed_digest();
        if expected == observed {
            println!("✓ Declared capabilities verified");
            println!("Fingerprint: {observed}");
            return Ok(0);
        }

        println!("✗ Capability drift detected");
        println!("Expected: {expected}");
        println!("Observed: {observed}");
        return Ok(2);
    }

    let lock_path = lock_path.unwrap_or("toolseal.lock");
    let lock = read_lock(lock_path)?;
    let verification = verify_lock(&lock, &tools)?;
    if verification.matches {
        println!("✓ {} declared capabilities verified", lock.tool_count);
        println!("Fingerprint: {}", verification.observed_fingerprint);
        return Ok(0);
    }

    println!("✗ Capability drift detected");
    print_diff(&verification.diff);
    println!("Expected: {}", verification.expected_fingerprint);
    println!("Observed: {}", verification.observed_fingerprint);
    Ok(2)
}

fn diff(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let path = required_catalog_path(args, "diff")?;
    let lock_path = option_value(args, "--lock")?.unwrap_or("toolseal.lock");
    reject_known_options_only(args, 1, &["--lock"])?;

    let observed = read_catalog(path)?;
    let lock = read_lock(lock_path)?;
    let diff = diff_catalogs(&lock.tools, &observed)?;
    if diff.is_empty() {
        println!("No declared capability changes.");
        return Ok(0);
    }

    print_diff(&diff);
    Ok(2)
}

fn read_catalog(path: &str) -> Result<Vec<serde_json::Value>, Box<dyn Error>> {
    let input = fs::read_to_string(path)?;
    Ok(parse_catalog(&input)?)
}

fn read_lock(path: &str) -> Result<ToolSealLock, Box<dyn Error>> {
    let input = fs::read_to_string(path)?;
    Ok(parse_lock(&input)?)
}

fn write_lock(path: &str, lock: &ToolSealLock) -> Result<(), Box<dyn Error>> {
    let mut encoded = serde_json::to_string_pretty(lock)?;
    encoded.push('\n');
    fs::write(path, encoded)?;
    Ok(())
}

fn required_catalog_path<'a>(args: &'a [String], command: &str) -> Result<&'a str, io::Error> {
    args.first()
        .map(String::as_str)
        .filter(|value| !value.starts_with('-'))
        .ok_or_else(|| invalid_input(format!("{command} requires a catalog JSON path")))
}

fn option_value<'a>(args: &'a [String], option: &str) -> Result<Option<&'a str>, io::Error> {
    let mut found = None;
    let mut index = 1;
    while index < args.len() {
        if args[index] == option {
            if found.is_some() {
                return Err(invalid_input(format!(
                    "{option} may only be specified once"
                )));
            }
            let Some(value) = args.get(index + 1) else {
                return Err(invalid_input(format!("{option} requires a value")));
            };
            if value.starts_with('-') {
                return Err(invalid_input(format!("{option} requires a value")));
            }
            found = Some(value.as_str());
            index += 2;
            continue;
        }
        index += 1;
    }
    Ok(found)
}

fn reject_extra_args(
    args: &[String],
    positional_count: usize,
    command: &str,
) -> Result<(), io::Error> {
    if args.len() != positional_count {
        return Err(invalid_input(format!("unexpected arguments for {command}")));
    }
    Ok(())
}

fn reject_known_options_only(
    args: &[String],
    positional_count: usize,
    allowed_options: &[&str],
) -> Result<(), io::Error> {
    let mut index = positional_count;
    while index < args.len() {
        let option = args[index].as_str();
        if !allowed_options.contains(&option) {
            return Err(invalid_input(format!("unknown option: {option}")));
        }
        if args.get(index + 1).is_none() {
            return Err(invalid_input(format!("{option} requires a value")));
        }
        index += 2;
    }
    Ok(())
}

fn print_diff(diff: &CatalogDiff) {
    if !diff.added.is_empty() {
        println!("Added:");
        for name in &diff.added {
            println!("+ {name}");
        }
    }
    if !diff.removed.is_empty() {
        println!("Removed:");
        for name in &diff.removed {
            println!("- {name}");
        }
    }
    if !diff.changed.is_empty() {
        println!("Changed:");
        for change in &diff.changed {
            if change.fields.is_empty() {
                println!("~ {}", change.name);
            } else {
                println!("~ {} ({})", change.name, change.fields.join(", "));
            }
        }
    }
}

fn invalid_input(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

fn print_usage() {
    eprintln!(
        "ToolSeal — a lockfile for MCP server capabilities\n\n\
Usage:\n\
  toolseal inspect <catalog.json>\n\
  toolseal lock <catalog.json> [--output toolseal.lock]\n\
  toolseal verify <catalog.json> [--lock toolseal.lock]\n\
  toolseal verify <catalog.json> --expected sha256:<digest>\n\
  toolseal diff <catalog.json> [--lock toolseal.lock]\n\n\
  toolseal --version\n\n\
Input may be a raw tool array, a tools/list result, or a JSON-RPC response containing result.tools."
    );
}
