# Publish a release

[← Back to Soletrando](../README.md)

1. Open [Manual Release](https://github.com/guibeira/soletrando/actions/workflows/manual-release.yml) → **Run workflow**.
2. Select `main` and enter a new version such as `0.0.2` (MAJOR.MINOR.PATCH). It must be newer than all existing version tags.
3. Leave **Dry run** unchecked to publish, or check it to build all installers without committing, tagging, or publishing.

The workflow tests and builds Linux, macOS Intel, macOS Apple Silicon, and the smartphone APK. All platform jobs must succeed before publication. Then it synchronizes and commits the version metadata, creates the tag, gathers changes since the previous release, and publishes the downloads and SHA256SUMS. If `main` changed during the builds, run again to include the latest changes.

## Signing policy

Without Apple production signing secrets, the workflow automatically publishes a preview release with ad hoc Mac signing. With all five Apple secrets configured, it signs and notarizes the Mac builds for a stable release. Incomplete signing blocks publication. The signed smartphone APK always uses the same persistent signing key.

Repository Actions Secrets:

- `SOLETRANDO_MOBILE_KEYSTORE_BASE64` — Base64-encoded private PKCS#12 signing key with alias `soletrando`.
- `SOLETRANDO_MOBILE_KEYSTORE_PASSWORD` — its password. Keep a secure backup of the key and password outside Git to preserve update compatibility.
- For stable macOS: `MACOS_CERTIFICATE_BASE64`, `MACOS_CERTIFICATE_PASSWORD`, `MACOS_NOTARY_APPLE_ID`, `MACOS_NOTARY_APP_PASSWORD`, and `MACOS_NOTARY_TEAM_ID` — Developer ID Application certificate and notarization credentials.

Never commit signing credentials or private keys. The workflow verifies the signed APK metadata, verifies Mac signing, and publishes file checksums. The [Releases page](https://github.com/guibeira/soletrando/releases) is the public download source.
