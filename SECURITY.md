# Security policy

## Supported versions

Security fixes go into the newest release. Install the latest version from [GitHub releases](https://github.com/regexbaba/fliQ/releases) before you report a problem.

## Report a vulnerability

Please do not describe a vulnerability in a public issue.

1. Open [a private report](https://github.com/regexbaba/fliQ/security/advisories/new). You need a GitHub account.
2. If that page is not available, open a public issue that only asks for a private contact. Leave out every detail.

English and Turkish are welcome. Include the fliQ version, your Windows version, what an attacker could do and the steps to reproduce it. Send a small sample file that you made yourself instead of a private one.

fliQ is maintained by one person in their free time. You will get an answer as soon as possible, and credit in the release notes if you want it. Please wait for a fixed release before you publish the details.

## What matters most

- A file that runs code, writes outside its folder or reads other files when fliQ converts it.
- An update, FFmpeg or PDFium download that gets past the checksum or signature checks.
- Anything that lets another program use the fliQ worker or the `fliq-open` links to change files.
- Metadata that remains after **Remove location & metadata**.

A SmartScreen warning is not a vulnerability. Current releases are unsigned, as the [code signing policy](README.md#code-signing-policy) explains.
