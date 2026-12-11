use sinota::ui::command_reference_generator::{check_command_references, write_command_references};
use std::env;

fn main() {
    let arguments = env::args().skip(1).collect::<Vec<_>>();
    let root = match env::current_dir() {
        Ok(root) => root,
        Err(error) => exit_with_error(format!("cannot determine current directory: {error}")),
    };

    let result = match arguments.as_slice() {
        [argument] if argument == "--write" => write_command_references(&root),
        [argument] if argument == "--check" => check_command_references(&root),
        _ => {
            exit_with_error(format!(
                "usage: {} --write | --check",
                executable_name(&root)
            ));
        }
    };

    if let Err(error) = result {
        exit_with_error(error.to_string());
    }
}

fn executable_name(root: &std::path::Path) -> String {
    root.join("generate_command_references")
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("generate_command_references")
        .to_owned()
}

fn exit_with_error(message: String) -> ! {
    eprintln!("generate_command_references: {message}");
    std::process::exit(1);
}
