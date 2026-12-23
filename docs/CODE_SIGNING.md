# Code signing policy

**Status:** releases are not signed yet. The project is preparing to apply to SignPath Foundation. The credit below applies to releases that are signed after it is accepted:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

## What is signed

`Countlet.exe` and `Countlet-Setup.exe`, and nothing else. Both are built from a version tag of this repository by [GitHub Actions](../.github/workflows/release.yml), never on somebody's own computer. Countlet contains no closed-source components.

## Proof of origin

Apart from the signature that Windows checks, GitHub signs a statement for both files that they were built from this repository. With the [GitHub CLI](https://cli.github.com) anyone can check a download. Replace OWNER with the owner of this repository:

```
gh attestation verify Countlet-Setup.exe -R OWNER/countlet
```

This does not stop Windows from warning about an unknown publisher. Only the signature above does, in time.

## Who does what

| Role | Who |
|---|---|
| Committer and reviewer | Rushil Dharwal, owner of this repository |
| Approver | Rushil Dharwal, owner of this repository |

- Changes from others are reviewed by a committer before they are accepted.
- Each signing request is approved by hand, after the tests have passed.
- Everyone in these roles uses multi-factor authentication for GitHub and SignPath.

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. The [privacy policy](../PRIVACY.md) lists what is stored on the computer.

## Report a misuse

If a file is signed as Countlet and you doubt that it comes from here, please report it as described in [SECURITY.md](../SECURITY.md).
