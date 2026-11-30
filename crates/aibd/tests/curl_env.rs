//! UC8 (DESIGN-update-notice-08de5-1130; 3e53b REVIEW-updcheck M1): the curl aibd starts for
//! update_check and provider_fetch has nothing of aibd's environment; on Windows only
//! SystemRoot, which its TLS needs. An integration test, so the per-platform expectation sits
//! outside `src/` (3e53b REVIEW-platformcfg M1: OS-specific code only in the platform layer).

#[test]
fn curl_starts_with_only_what_it_needs() {
    // no curl found is a failure here, not a silent pass (3e53b REVIEW-updcheck note)
    let curl = aibd::provider_fetch::curl_path().expect("reason: no_curl_path");
    let c = aibd::provider_fetch::curl_command(&curl);
    let envs: Vec<String> = c
        .get_envs()
        .filter(|(_, v)| v.is_some())
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    #[cfg(windows)]
    assert_eq!(envs, ["SystemRoot"], "reason: windows_env {envs:?}");
    #[cfg(not(windows))]
    assert!(envs.is_empty(), "reason: unix_env {envs:?}");
}
