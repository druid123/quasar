<div align="center">

<img src="../../assets/codebase-256.png" alt="QUASAR Terminal Logo" width="112" height="112" />

# QUASAR Terminal

**Espacio de trabajo nativo en Rust para SSH/SFTP, RDP, VNC, gestión de archivos, edición de código y diagnóstico de red.**

Gratuito y de código abierto para uso personal y empresarial — sin Electron, sin cuentas, sin muros de pago y sin telemetría.

[English](../../README.md) | [Deutsch](README.de.md) | **Español** | [Français](README.fr.md) | [简体中文](README.zh-CN.md) | [Русский](README.ru.md)

</div>

---

## ¿Por qué QUASAR Terminal?

- **Rendimiento nativo en Rust:** inicio instantáneo, actualización de interfaz basada en eventos y consumo de CPU/GPU cercano a cero en reposo.
- **Todo en una sola ventana:** SSH/SFTP/SCP, RDP (IronRDP), VNC, FTP/FTPS, SMB/NFS, S3, terminales locales, puertos serie, túneles, macros y herramientas de red.
- **100 % gratuito para particulares y empresas:** licencia Apache-2.0, sesiones ilimitadas, sin dependencia de la nube y sin telemetría.
- **Seguridad por diseño:** bóveda cifrada integrada con el sistema operativo (Windows DPAPI / Credential Manager, Linux Secret Service). El asistente de IA es opcional, está desactivado por defecto y exige consentimiento explícito por sesión SSH.

## Características principales

- **SSH + SSH Explorer:** una única sesión SSH para terminal y árbol de archivos, arrastrar y soltar, sincronización de directorios, reanudación de transferencias, reconexión automática, gráfico de CPU en vivo, hosts de salto y proxies.
- **RDP y VNC:** multimonitor, control de portapapeles, redirección de discos, audio, tarjetas inteligentes, RD Gateway e importación/exportación `.rdp`.
- **Gestor de archivos de doble panel:** endpoints independientes (Local, SSH/SFTP, FTP/FTPS, SMB, NFS, S3), copia directa servidor a servidor, indicador de progreso en dos capas, búsqueda recursiva y Drag & Drop nativo en Wayland.
- **Editor de código integrado:** resaltado de sintaxis (`syntect`/`two-face`), Buscar y Reemplazar con expresiones regulares, formateo JSON/XML y guardado con `sudo`.
- **Diagnóstico de red y servidores locales:** monitor Ping multihost con gráficos y exportación CSV, Traceroute con mapa, escáner de puertos, Wake-on-LAN, soporte completo de IPv6 y servidores locales SFTP/HTTP/TFTP/VNC/NFS.
- **6 idiomas de interfaz:** English, Deutsch, Español, Français, 简体中文, Русский (escalado DPI 75–250 %).

## Instalación

Descarga la última versión desde [GitHub Releases](https://github.com/druid123/quasar/releases) (Windows x64 ZIP / Fedora Linux RPM) o compila desde el código fuente:

```bash
git clone https://github.com/druid123/quasar.git
cd quasar
cargo build --release --locked
```

## Licencia y atribución

Licenciado bajo **Apache License 2.0** — consulta [LICENSE](../../LICENSE) y [NOTICE](../../NOTICE).  
Cualquier fork o redistribución debe conservar los avisos de atribución incluidos en [NOTICE](../../NOTICE) conforme a la sección 4(d) de Apache-2.0.

Copyright © 2026 Andrey Filatov, Egor Filatov.
