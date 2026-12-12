# Security Policy

## Reporting a vulnerability

Report vulnerabilities privately through GitHub:
[Report a vulnerability](https://github.com/hydralauncher/hydra/security/advisories/new).
Only the maintainers see the report.

Don't report a vulnerability in a public issue, a pull request, Discord or any
other public channel.

Please include:

- what is affected (the desktop app, the web app, the update system, an API
  endpoint) and which version;
- the steps to reproduce it, with a proof of concept if you have one;
- what an attacker gains.

We reply in the advisory, keep you posted while we work on a fix, and credit
you in the published advisory unless you ask us not to.

## Supported versions

Only the newest releases get security fixes:

- the desktop app's latest stable release (5.x);
- the Electron app's latest release (4.4.x), until it is retired;
- the web app at [app.hydralauncher.gg](https://app.hydralauncher.gg).

## Scope

In scope: the code in this repository and Hydra's own services on
hydralauncher.gg and its subdomains.

Out of scope: the games, download sources and file hosters Hydra lets you
use, which Hydra doesn't run, and reports from automated scanners without a
working proof of concept.
