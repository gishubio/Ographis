# Code signing policy

Ographis for Windows is not signed with a code-signing certificate yet. Windows SmartScreen
may therefore warn the first time `ographis.exe` starts, with *Unknown publisher*: choose
*More info* and *Run anyway*. What shows that a download is ours is where it comes from, its
checksum and GitHub's attestation of how it was built, described under *Checking a download*
below. When the releases are signed, this page will say by whom.

## What is to be signed

- `ographis.exe`, the program with its window
- `og.exe`, the program for the command line, which also serves the MCP server

Both are built from the source code in this repository, and nothing else is to be signed
with the project's certificate. The release also holds files that others have built: GDAL,
PROJ and the libraries they need, from [OSGeo4W](https://trac.osgeo.org/osgeo4w/). These keep
the signatures their makers gave them, or none. All of them are open source; the
`.cdx.json` file of each release lists every part with its version and licence.

## How a release is built

1. A tag with the version, such as `0.97.5`, is pushed to this repository.
2. GitHub Actions builds the release on a Windows runner that GitHub provides, from that
   tag, and runs the tests.
3. The workflow writes `SHA256SUMS`, attests the build and the SBOM, and makes a draft
   release on GitHub.
4. The maintainer looks the draft over and publishes it.

When the releases are signed, the files will be signed between steps 2 and 3, and only after
the approver has looked over and approved the request.

The workflow is `.github/workflows/release.yml`. The workflows and build scripts are
reviewed as source code: a change to them goes through the same review as any other change.

## Team roles

| Role | Member |
| --- | --- |
| Committer and reviewer | [Magnus Nilsson (@gishubio)](https://github.com/gishubio) |
| Approver of releases | [Magnus Nilsson (@gishubio)](https://github.com/gishubio) |

Only the owner of the repository can push to it. Changes from others come as pull requests,
which the reviewer reads before they are merged. Everyone with a role signs in to GitHub with
two-factor authentication.

## Where to get it

Ographis is published only on the
[releases page of this repository](https://github.com/gishubio/Ographis/releases). A copy from
anywhere else is not ours.

## Checking a download

- The zip file against the repository: `gh attestation verify <file> --repo gishubio/Ographis`
  shows that it was built by the release workflow of this repository, from the tag of its
  version.
- The files against `SHA256SUMS` of the release: `Get-FileHash <file>` gives the same
  checksum.

## Reporting a problem

If a file seems wrong, such as a copy that is not on the releases page, or a checksum or
an attestation that does not check out, please do not open a public issue. Use *Report a
vulnerability* under the *Security* tab of this repository, as described in
[SECURITY.md](SECURITY.md).

## Privacy

What Ographis sends over the network, and when, is described in [PRIVACY.md](PRIVACY.md).
