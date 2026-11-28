# Security Policy

## Supported Versions

Security updates are provided for the latest minor release of **iPort**:

| Version | Supported |
| :--- | :--- |
| `0.1.x` | Yes |

---

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues, discussions, or pull requests.

Instead, report vulnerabilities privately using **GitHub Private Vulnerability Reporting**:

- Open a private advisory at [github.com/yegekucuk/iPort/security/advisories/new](https://github.com/yegekucuk/iPort/security/advisories/new)

### What to Include

To help reproduce and resolve the issue quickly, please include:

- A clear description of the vulnerability and potential impact
- Steps to reproduce or a minimal proof of concept
- Affected iPort version, operating system, and architecture
- Any suggested mitigation or fix, if known

### Response Expectations

- You should receive an acknowledgment within **72 hours**.
- Once confirmed, we will work on a fix and coordinate disclosure timing with you before publishing a security advisory and release.

---

## Verifying Release Integrity

Every GitHub Release includes a `SHA256SUMS.txt` file. Always verify downloaded installers before running them:

```bash
sha256sum -c SHA256SUMS.txt
```
