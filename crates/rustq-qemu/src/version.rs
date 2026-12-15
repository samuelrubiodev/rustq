/// Parses a QEMU version string from the output of `qemu-system-x86_64 --version` or `qemu-img --version`.
///
/// Example input:
/// `QEMU emulator version 9.2.0 (v9.2.0-12066-g...)`
pub fn parse_qemu_version(output: &str) -> Option<String> {
    let first_line = output.lines().find(|line| !line.trim().is_empty())?.trim();

    let marker = "version ";
    let idx = first_line.find(marker)?;
    let rest = &first_line[idx + marker.len()..];
    let version_token = rest.split_whitespace().next()?;
    let cleaned =
        version_token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-');

    if cleaned.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        Some(cleaned.to_string())
    } else {
        None
    }
}
