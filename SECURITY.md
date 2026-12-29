# Security

Oxbow keeps database passwords and SSH keys, and lets AI agents reach databases with the permissions you give them.
A security bug here can expose someone's data, so please report it privately first.

## Reporting a vulnerability

Use GitHub's private reporting: **Security › Report a vulnerability** in this repository. Do not open a public
issue, pull request or discussion for it.

Include what you can of:

- what an attacker can do, and what they need first (a malicious database server, an agent, local access…);
- the steps to reproduce it, or a proof of concept;
- the Oxbow version, the operating system and the database engine.

Oxbow is made by one person, so the timing is honest rather than fast: I reply within 7 days, keep you updated while
I work on a fix, and publish it as soon as it is ready. Once a fixed version is out, the advisory is published with
credit to you, unless you prefer to stay anonymous.

## Supported versions

Only the latest release gets security fixes. Oxbow updates itself, so the fix reaches everyone who has updates on.

## What counts

In scope, for example:

- reading saved passwords, SSH keys or secrets from outside Oxbow, or Oxbow storing them in plain text;
- an AI agent getting past what the user allowed: a hidden table or column, a protected connection, a statement
  that should wait for review, or a connection the user did not share;
- a database server or a file that Oxbow opens (an import, a backup, a connection link) running code or reaching
  files on the user's computer;
- an update that is not signed by Oxbow being installed.

Out of scope:

- attacks that need someone who already controls the user's account or computer;
- vulnerabilities in the database servers themselves, or in an agent;
- what a user is allowed to do with their own database permissions;
- reports from automated scanners with no way to exploit them.

Thank you for helping keep Oxbow's users safe.
