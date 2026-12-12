# Code signing policy

Ographis for Windows is to be signed through the open-source programme of SignPath
Foundation. Until that is in place, the releases are not signed, and Windows may ask before
the program starts.

Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

## What is signed

- `ographis.exe`, the program with its window
- `og.exe`, the program for the command line, which also serves the MCP server

Both are built from the source code in this repository, and nothing else is signed with the
project's certificate. The release also holds files that others have built: GDAL, PROJ and
the libraries they need, from [OSGeo4W](https://trac.osgeo.org/osgeo4w/). These keep the
signatures their makers gave them, or none. All of them are open source; the
`.cdx.json` file of each release lists every part with its version and licence.

## How a release is built and signed

1. A tag with the version, such as `0.97.3`, is pushed to this repository.
2. GitHub Actions builds the release on a Windows runner that GitHub provides, from that
   tag, and runs the tests.
3. The unsigned files are sent to SignPath, which checks that they were built by that
   workflow from this repository.
4. The approver looks over the request and approves it. Nothing is signed without that.
5. The signed files come back to the workflow, which writes `SHA256SUMS`, attests the build
   and the SBOM, and makes a draft release on GitHub.
6. The maintainer looks the draft over and publishes it.

The workflow is `.github/workflows/release.yml`. Until signing is in place it does steps 1, 2,
5 and 6, without SignPath.

The workflows and build scripts are reviewed as source code: a change to them goes through
the same review as any other change.

## Team roles

| Role | Member |
| --- | --- |
| Committer and reviewer | [Magnus Nilsson (@gishubio)](https://github.com/gishubio) |
| Approver | [Magnus Nilsson (@gishubio)](https://github.com/gishubio) |

Only the owner of the repository can push to it. Changes from others come as pull requests,
which the reviewer reads before they are merged. Everyone with a role signs in to GitHub and
SignPath with two-factor authentication.

## Where to get it

Ographis is published only on the
[releases page of this repository](https://github.com/gishubio/Ographis/releases). A copy from
anywhere else is not ours.

## Checking a download

- In Windows: right-click `ographis.exe` → *Properties* → *Digital Signatures*. The signer is
  SignPath Foundation.
- In PowerShell: `Get-AuthenticodeSignature .\ographis.exe` says *Valid*.
- The zip file against the repository: `gh attestation verify <file> --repo gishubio/Ographis`.
- The files against `SHA256SUMS` of the release: `Get-FileHash <file>`.

## Reporting a problem

If a signed file seems wrong, such as a copy that is not on the releases page, or a
signature that does not check out, please do not open a public issue. Use *Report a
vulnerability* under the *Security* tab of this repository, as described in
[SECURITY.md](SECURITY.md).

## Privacy

What Ographis sends over the network, and when, is described in [PRIVACY.md](PRIVACY.md).
