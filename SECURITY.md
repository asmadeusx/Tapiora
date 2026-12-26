# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| v0.x (pre-release) | Best effort |
| v1.0+ | Yes |

## Reporting a Vulnerability

Please do not open public issues for security vulnerabilities.

Report privately via GitHub Security Advisories:
<https://github.com/asmadeusx/tapiora/security/advisories/new>

Include:

- affected version / commit;
- steps to reproduce;
- impact assessment;
- suggested fix (if any).

We aim to acknowledge reports within 72 hours and provide a fix or mitigation plan.

## Security Notes for Operators

- `.env` must have permissions `0600` and must never be committed or baked into images.
- Only Caddy (80/443) is exposed publicly; PostgreSQL and backend stay on the Docker network.
- Never log passwords, session cookies, password reset tokens, or SMTP credentials.
- Default TLS mode uses Caddy internal CA; use `--tls=off` only in trusted networks.
