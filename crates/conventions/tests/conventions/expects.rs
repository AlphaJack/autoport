//! A call that `clippy.toml` disallows says why where it is made: an `expect` on the function that makes it, not on a
//! whole module, so that a second call elsewhere in the module is caught.

/// Whether `source` expects `clippy::disallowed_methods` for a whole module other than an inline `mod tests`.
fn module_wide(source: &str) -> bool {
    let mut in_tests = false;
    source.lines().any(|line| {
        let trimmed = line.trim_start();
        if trimmed.starts_with("mod ") && trimmed.ends_with('{') {
            in_tests = trimmed == "mod tests {";
        }
        let inner = trimmed.starts_with("#![expect(") || trimmed.starts_with("#![allow(");
        inner
            && trimmed.contains("clippy::disallowed_methods")
            && !(in_tests && line.starts_with(' '))
    })
}

#[test]
fn a_disallowed_method_is_expected_one_function_at_a_time() {
    let module_wide: Vec<String> = super::support::all_sources()
        .into_iter()
        .filter(|(file, source)| !super::support::is_test_file(file) && module_wide(source))
        .map(|(file, _)| file)
        .collect();
    assert!(
        module_wide.is_empty(),
        "a module-wide expect of clippy::disallowed_methods, which belongs on each function that \
         calls the method:\n{}",
        module_wide.join("\n")
    );
}

#[test]
fn a_module_wide_expect_is_found_and_one_on_a_function_or_in_tests_is_not() {
    assert!(module_wide(
        "#![expect(clippy::disallowed_methods, reason = \"io\")]\nfn a() {}\n"
    ));
    assert!(module_wide(
        "mod inner {\n    #![allow(clippy::disallowed_methods)]\n}\n"
    ));
    assert!(!module_wide(
        "#[expect(clippy::disallowed_methods, reason = \"io\")]\nfn a() {}\n"
    ));
    assert!(!module_wide(
        "mod tests {\n    #![expect(clippy::disallowed_methods)]\n}\n"
    ));
    assert!(!module_wide("#![expect(clippy::unwrap_used)]\n"));
}
