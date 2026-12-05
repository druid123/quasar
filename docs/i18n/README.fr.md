<div align="center">

<img src="../../assets/codebase-256.png" alt="QUASAR Terminal Logo" width="112" height="112" />

# QUASAR Terminal

**Espace de travail natif en Rust pour SSH/SFTP, RDP, VNC, gestion de fichiers, édition de code et diagnostic réseau.**

Gratuit et open source pour un usage personnel et professionnel — sans Electron, sans compte, sans abonnement et sans télémétrie.

[English](../../README.md) | [Deutsch](README.de.md) | [Español](README.es.md) | **Français** | [简体中文](README.zh-CN.md) | [Русский](README.ru.md)

</div>

---

## Pourquoi QUASAR Terminal ?

- **Performance native en Rust :** démarrage instantané, réveil d'interface piloté par événements et charge CPU/GPU quasi nulle au repos.
- **Tout-en-un dans une seule fenêtre :** SSH/SFTP/SCP, RDP (IronRDP), VNC, FTP/FTPS, SMB/NFS, S3, terminaux locaux, ports série, tunnels, macros et outils réseau.
- **100 % gratuit pour les particuliers et les entreprises :** licence Apache-2.0, nombre illimité de sessions, sans compte cloud et sans télémétrie.
- **Sécurité par conception :** coffre-fort chiffré adossé au système (Windows DPAPI / Credential Manager, Linux Secret Service). L'assistant IA est désactivé par défaut et nécessite un consentement explicite par session SSH.

## Fonctionnalités clés

- **SSH + SSH Explorer :** une session SSH unique pour le terminal et l'explorateur de fichiers, glisser-déposer, synchronisation de répertoire, reprise de transferts, reconnexion automatique, graphique CPU en direct, hôtes de rebond et proxies.
- **RDP & VNC :** multi-écrans, contrôle du presse-papiers, redirection de lecteurs, audio, carte à puce, passerelle RD et import/export `.rdp`.
- **Gestionnaire de fichiers à double panneau :** endpoints indépendants (Local, SSH/SFTP, FTP/FTPS, SMB, NFS, S3), copie serveur-à-serveur, progression à deux niveaux, recherche récursive et glisser-déposer natif Wayland.
- **Éditeur de code intégré :** coloration syntaxique (`syntect`/`two-face`), Rechercher & Remplacer avec regex, formatage JSON/XML et sauvegarde avec `sudo`.
- **Outils réseau et serveurs locaux :** moniteur Ping multi-hôtes avec graphiques et export CSV, Traceroute sur carte, scanner de ports, Wake-on-LAN, support IPv6 complet et serveurs locaux SFTP/HTTP/TFTP/VNC/NFS.
- **6 langues d'interface :** English, Deutsch, Español, Français, 简体中文, Русский (mise à l'échelle DPI 75–250 %).

## Installation

Téléchargez la dernière version depuis [GitHub Releases](https://github.com/druid123/quasar/releases) (Windows x64 ZIP / Fedora Linux RPM) ou compilez depuis les sources :

```bash
git clone https://github.com/druid123/quasar.git
cd quasar
cargo build --release --locked
```

## Licence et attribution

Distribué sous licence **Apache License 2.0** — voir [LICENSE](../../LICENSE) et [NOTICE](../../NOTICE).  
Tout fork ou redistribution doit conserver les mentions d'attribution du fichier [NOTICE](../../NOTICE) conformément à la section 4(d) de la licence Apache-2.0.

Copyright © 2026 Andrey Filatov, Egor Filatov.
