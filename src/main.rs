use std::env;
use std::fs;
use std::path::Path;
use std::process::{self, Command};

fn print_help() {
    println!("Calvin — Package & Driver Manager for Myla v0.1.0");
    println!();
    println!("USAGE:");
    println!("    calvin init                      Create a new Myla app (calvin.toml + main.myla)");
    println!("    calvin init --driver <name>      Scaffold a new Myla driver crate");
    println!("    calvin install <pkg/url/file>    Install a .myla package or build a Myla driver");
    println!("    calvin remove <pkg>              Remove an installed package or driver");
    println!("    calvin list                      List installed packages and drivers");
    println!("    calvin run [file.myla]           Run project via Myla");
}

fn cmd_init() {
    if !Path::new("calvin.toml").exists() {
        let manifest = "[package]\nname = \"my-myla-app\"\nversion = \"0.1.0\"\nentry = \"main.myla\"\n\n[dependencies]\n";
        fs::write("calvin.toml", manifest).expect("Failed to write calvin.toml");
        println!("Created calvin.toml");
    }
    if !Path::new("main.myla").exists() {
        let starter = "print(\"Hello from Calvin + Myla!\");\n";
        fs::write("main.myla", starter).expect("Failed to write main.myla");
        println!("Created main.myla");
    }
    fs::create_dir_all("myla_modules").ok();
}

fn cmd_init_driver(name: &str) {
    let dir = format!("myla_{}", name);
    fs::create_dir_all(format!("{}/src", dir)).expect("Failed to create driver directory");

    let cargo_toml = format!(
        "[package]\nname = \"myla_{}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\ncrate-type = [\"cdylib\"]\n\n[dependencies]\n",
        name
    );
    fs::write(format!("{}/Cargo.toml", dir), cargo_toml).expect("Failed to write Cargo.toml");

    let lib_rs = format!(
        "// Myla Driver: {}\n// Build and install locally with: calvin install ./{}\n\npub fn driver_name() -> &'static str {{\n    \"{}\"\n}}\n",
        name, dir, name
    );
    fs::write(format!("{}/src/lib.rs", dir), lib_rs).expect("Failed to write src/lib.rs");

    println!("Scaffolded Myla driver in ./{}/", dir);
    println!("Install it into a Myla project with: calvin install ./{}", dir);
}

fn build_if_driver(dest_dir: &str, pkg_name: &str) -> bool {
    let cargo_path = format!("{}/Cargo.toml", dest_dir);
    if !Path::new(&cargo_path).exists() {
        return false;
    }

    println!("Detected Myla driver '{}', compiling with Cargo...", pkg_name);
    let status = Command::new("cargo")
        .args(["build", "--release"])
        .current_dir(dest_dir)
        .status()
        .expect("Failed to execute cargo");

    if !status.success() {
        eprintln!("Error: Failed to compile driver '{}'", pkg_name);
        process::exit(1);
    }

    let clean_name = pkg_name.strip_prefix("myla_").unwrap_or(pkg_name);
    let lib_filename = if cfg!(target_os = "macos") {
        format!("libmyla_{}.dylib", clean_name)
    } else if cfg!(target_os = "windows") {
        format!("myla_{}.dll", clean_name)
    } else {
        format!("libmyla_{}.so", clean_name)
    };

    let built_path = format!("{}/target/release/{}", dest_dir, lib_filename);
    let final_dest = format!("{}/{}", dest_dir, lib_filename);

    if Path::new(&built_path).exists() {
        fs::copy(&built_path, &final_dest).expect("Failed to copy compiled driver binary");
        println!("Compiled driver ready -> {}", final_dest);
    }

    true
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_name = entry.file_name();
        if file_name == "target" || file_name == ".git" {
            continue;
        }
        let dest_path = dst.join(file_name);
        if entry.path().is_dir() {
            copy_dir_recursive(&entry.path(), &dest_path)?;
        } else {
            fs::copy(entry.path(), dest_path)?;
        }
    }
    Ok(())
}

fn cmd_install(source: &str) {
    fs::create_dir_all("myla_modules").expect("Failed to create myla_modules");

    let raw_stem = Path::new(source)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pkg")
        .trim_end_matches(".git");

    let pkg_name = raw_stem.strip_prefix("myla_").unwrap_or(raw_stem);
    let dest_dir = format!("myla_modules/{}", pkg_name);

    if Path::new(&dest_dir).exists() {
        fs::remove_dir_all(&dest_dir).ok();
    }

    let source_path = Path::new(source);

    if source.starts_with("http://") || source.starts_with("https://") {
        let status = Command::new("git")
            .args(["clone", "--depth", "1", source, &dest_dir])
            .status()
            .expect("Failed to run git");
        if !status.success() {
            eprintln!("Error: Failed to clone '{}'", source);
            process::exit(1);
        }
        fs::remove_dir_all(format!("{}/.git", dest_dir)).ok();
    } else if source_path.is_dir() {
        copy_dir_recursive(source_path, Path::new(&dest_dir))
            .expect("Failed to copy local package/driver directory");
    } else if source_path.is_file() {
        fs::create_dir_all(&dest_dir).expect("Failed to create package directory");
        let dest_file = format!("{}/index.myla", dest_dir);
        fs::copy(source_path, &dest_file).expect("Failed to copy package file");
    } else if source.contains('/') && !source.starts_with('.') {
        let url = format!("https://github.com/{}.git", source);
        let status = Command::new("git")
            .args(["clone", "--depth", "1", &url, &dest_dir])
            .status()
            .expect("Failed to run git");
        if !status.success() {
            eprintln!("Error: Failed to install '{}'", source);
            process::exit(1);
        }
        fs::remove_dir_all(format!("{}/.git", dest_dir)).ok();
    } else {
        eprintln!("Error: Package or driver '{}' not found.", source);
        process::exit(1);
    }

    let is_driver = build_if_driver(&dest_dir, pkg_name);
    let kind = if is_driver { "driver" } else { "package" };
    println!("Calvin installed {} '{}' -> {}/", kind, pkg_name, dest_dir);

    if let Ok(mut toml) = fs::read_to_string("calvin.toml") {
        let entry = format!("{} = \"{}\"\n", pkg_name, source);
        if !toml.contains(&format!("{} =", pkg_name)) {
            toml.push_str(&entry);
            fs::write("calvin.toml", toml).ok();
        }
    }
}

fn cmd_remove(pkg: &str) {
    let dest_dir = format!("myla_modules/{}", pkg);
    if Path::new(&dest_dir).exists() {
        fs::remove_dir_all(&dest_dir).expect("Failed to remove package/driver");
        println!("Removed '{}'", pkg);
    } else {
        eprintln!("Package or driver '{}' is not installed.", pkg);
    }
}

fn cmd_list() {
    match fs::read_dir("myla_modules") {
        Ok(entries) => {
            println!("Installed Myla packages & drivers:");
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(name) = entry.file_name().to_str() {
                    let tag = if path.join("Cargo.toml").exists() {
                        "[driver]"
                    } else {
                        "[pkg]"
                    };
                    println!("  - {} {}", name, tag);
                }
            }
        }
        Err(_) => println!("Nothing installed (myla_modules/ not found)."),
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_help();
        return;
    }

    match args.first().map(|s| s.as_str()).unwrap_or("") {
        "init" => {
            if args.get(1).map(|s| s.as_str()) == Some("--driver") {
                let name = args.get(2).map(|s| s.as_str()).unwrap_or("custom");
                cmd_init_driver(name);
            } else {
                cmd_init();
            }
        }
        "install" | "add" | "i" => {
            if args.len() < 2 {
                eprintln!("Usage: calvin install <file.myla | ./driver_dir | user/repo | url>");
                process::exit(1);
            }
            cmd_install(&args[1]);
        }
        "remove" | "rm" => {
            if args.len() < 2 {
                eprintln!("Usage: calvin remove <name>");
                process::exit(1);
            }
            cmd_remove(&args[1]);
        }
        "list" | "ls" => cmd_list(),
        "run" => {
            let entry = args.get(1).map(|s| s.as_str()).unwrap_or("main.myla");
            let status = Command::new("myla")
                .arg(entry)
                .status()
                .expect("Failed to launch myla");
            process::exit(status.code().unwrap_or(0));
        }
        "-h" | "--help" => print_help(),
        other => {
            eprintln!("Unknown calvin command: '{}'\n", other);
            print_help();
            process::exit(1);
        }
    }
}
