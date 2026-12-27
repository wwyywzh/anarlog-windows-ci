//! Google's `antigravity-acp` agent as the ACP registry publishes it, pinned by size and SHA-256.
//! https://github.com/agentclientprotocol/registry/blob/main/antigravity-acp/agent.json

pub const VERSION: &str = "1.5.2";

pub struct Asset {
    pub version: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
    pub unpacked_bytes: u64,
    pub executable: &'static str,
    pub harness: &'static str,
    pub args: &'static [&'static str],
}

const WINDOWS_X64: Asset = Asset {
    version: VERSION,
    url: "https://dl.google.com/agy-extensions/releases/windows/agy-acp-server-1.5.2-windows-x86_64.zip",
    sha256: "5cbadd4f4df698572473d8890fc26ec2dc1724501f06e3a963941daec2bd21d6",
    bytes: 105_407_645,
    unpacked_bytes: 213_726_136,
    executable: "agy_acp_server.exe",
    harness: "localharness_external.exe",
    args: &[],
};

pub fn current() -> Option<&'static Asset> {
    Some(&WINDOWS_X64)
}
