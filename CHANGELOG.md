# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [3.0.7] - 2026-12-14

### Fixed
- **Montaje automático de `/workspace` al abrir VS Code Remote (`dev-forge ide`)**:
  - `dev-forge ide` monta ahora automáticamente la carpeta `--project` (o el directorio actual) en `/workspace` dentro de `forge-linux`/`forge-runner` mediante *transient shared folder* de VirtualBox (`VBoxManage`) antes de lanzar VS Code, creando `/workspace` como fallback si el montaje fallara para evitar el error `ENOENT: no such file or directory, scandir '/workspace'`.

## [3.0.6] - 2026-12-14

### Added
- **Soporte nativo de proyectos GUI Rust `egui` / `eframe` (Linux y Windows)**:
  - Detección automática en `forge-cli` (`ProjectType::RustEgui`) y `forge-gui` tanto para proyectos `egui`/`eframe` de crate único como workspaces multibinario (CLI + GUI).
  - Soporte completo de `--component all|cli|gui|test` en `forge-linux` y `forge-windows`, generando binarios portables (`<gui_bin>-linux-x86_64`, `<gui_bin>-windows-x86_64.exe`) y empaquetado nativo opcional (`.deb`, `.rpm`, `.AppImage` y `.msi` en `--package all`).
  - Añadidas dependencias gráficas X11/Wayland/OpenGL (`libxkbcommon-dev`, `libwayland-dev`, `libxcb-*`, `libgl1-mesa-dev`, `libegl1-mesa-dev`, `libfontconfig1-dev`) en `provision/ansible/linux.yml` y verificación idempotente previa al build para compatibilidad con boxes `v1.0.0` existentes.
- **Selección explícita del origen de la box al arrancar una VM (CLI y GUI)**:
  - **CLI (`dev-forge up <vm> [--box-source ask|github|build]`)**: si la box canónica (`olorinj/dev-forge-*`) aún no está instalada en Vagrant y hay terminal interactiva, pregunta al usuario si desea descargar la box precompilada desde GitHub Releases (`[1]`, recomendado) o crear y aprovisionar la VM localmente desde cero (`[2]`).
  - **GUI (`dev-forge-gui`)**: al pulsar **Arrancar VM** cuando la box no aparece instalada en Vagrant, muestra un diálogo modal (traducido a `es`, `en`, `zh`, `de` y `fr`) con las opciones **Descargar desde GitHub (Recomendado)**, **Crear / aprovisionar localmente** y **Cancelar**.

### Fixed
- **Resolución de VS Code (`code.cmd`) y VirtualBox (`VBoxManage.exe`) en Windows**:
  - `dev-forge ide` resuelve ahora `code.cmd` / `code-insiders.cmd` en `%LOCALAPPDATA%\Programs\Microsoft VS Code\bin\` y `C:\Program Files\Microsoft VS Code\bin\` en Windows.
  - `dev-forge-gui` resuelve `VBoxManage.exe` en `%VBOX_MSI_INSTALL_PATH%` y `C:\Program Files\Oracle\VirtualBox\VBoxManage.exe`, mostrando correctamente el estado real de las VMs en ejecución.
- **Limpieza de barra duplicada y CRUD completo de VMs y Boxes en CLI y GUI**:
  - Eliminada la duplicación de controles de máquina en la barra secundaria de **Máquinas** (dejando **Detener todas** y **Refrescar**).
  - Añadidos `dev-forge destroy <vm>` y `dev-forge box remove <name>` en CLI, junto con acciones de eliminación de VMs, boxes de Vagrant y archivos `.box` locales con confirmación modal en la GUI.
- **Arranque standalone sin carpeta `provision/` (`Vagrantfile`)**:
  - Condicionados los bloques `vm.provision` de `forge-linux`, `forge-windows` y `forge-runner` con `if File.exist?(...)` para que Vagrant no falle validando rutas de aprovisionamiento inexistentes en instalaciones standalone (`~/.dev-forge/runtime/`) al usar boxes precompiladas.

## [3.0.5] - 2026-12-14

### Fixed
- **Supresión de ventanas de consola emergentes en Windows GUI (`dev-forge-gui`)**:
  - Aplicado el flag nativo `CREATE_NO_WINDOW` (`0x08000000`) en todos los subprocesos lanzados por la GUI en Windows (`dev-forge-cli`, `VBoxManage`, `vagrant` y `powershell`), evitando que aparezcan ventanas negras al pulsar **Arrancar VM** o refrescar el estado.
- **Descarga automática de boxes desde GitHub Releases al arrancar una VM (`dev-forge up`)**:
  - Antes de ejecutar `vagrant up`, `dev-forge-cli` comprueba si la box canónica (`olorinj/dev-forge-linux`, `olorinj/dev-forge-windows` o `olorinj/dev-forge-runner`) está registrada en Vagrant; si falta, la descarga automáticamente desde GitHub Releases (`v1.0.0`) usando `curl.exe --retry 3` en Windows y la registra en Vagrant.
- **Ejecución 100% standalone sin clonar el repositorio (`Vagrantfile` embebido)**:
  - `dev-forge-cli` embebe ahora el `Vagrantfile` oficial (`include_str!`) y lo extrae automáticamente en `~/.dev-forge/runtime/Vagrantfile` cuando se instala de forma independiente (vía `install.ps1` o `.msi`).

## [3.0.4] - 2026-12-14

### Fixed
- **Empaquetado Windows MSI y GUI en `.github/workflows/release.yml`**:
  - Corregido el error `LGHT0103` (`light.exe` exit code 103) en `cargo-wix` pasando `--target ${{ matrix.target }} --nocapture` y separando el staging de `dev-forge-gui-windows-x86_64.exe` del empaquetado `.msi`.
- **Descarga robusta en `install.ps1`**:
  - Uso prioritario de `curl.exe -fsSL --retry 3` (nativo en Windows 10/11) con fallback a `Invoke-WebRequest` para evitar cortes de conexión en PowerShell 5.1 con redirecciones de GitHub Releases.

## [3.0.3] - 2026-12-14

### Fixed
- **Instalador remoto de Windows (`install.ps1` vía `irm ... | iex`)**:
  - Eliminado BOM UTF-8 y caracteres no-ASCII que provocaban error de comando `[Console]::OutputEncoding` en PowerShell 5.1 al ejecutar vía `irm | iex`.
  - Protegido `Split-Path` cuando `$MyInvocation.MyCommand.Path` es `$null` en ejecución remota, así como `$UserPath` nulo.
  - Si se ejecuta desde clon local sin `cargo`, ahora descarga automáticamente los binarios precompilados desde GitHub Releases en lugar de dejar un `dev-forge.cmd` roto apuntando a un `dev-forge.exe` inexistente.
  - Los wrappers `.cmd` solo se generan para los ejecutables realmente presentes.
- **Lanzador shim en Windows (`dev-forge-windows-x86_64.exe`)**:
  - `forge-shim` ahora también detecta binarios hermanos con nombre de asset de release (p. ej. `dev-forge-gui-windows-x86_64.exe` y `dev-forge-cli-windows-x86_64.exe`) en el mismo directorio, permitiendo lanzar la GUI sin renombrar los archivos descargados.
- **Pipeline de Release CI/CD (`.github/workflows/release.yml`) y empaquetado Windows MSI**:
  - Corregido el error de validación YAML de GitHub Actions al mover `secrets.TRUSTED_SIGNING_ENDPOINT` a `env:` a nivel de job.
  - Sustituido el runner retirado `macos-13` (que bloqueaba `build-cli` durante 24h) por `macos-latest` y desacoplado `build-gui` de `needs: build-cli` para que la GUI y el instalador `.msi` de Windows se compilen y publiquen en paralelo.
  - Corregido el empaquetado `cargo-wix` en Windows (`license = "MIT"`, instalación automática de WiX Toolset v3 si falta, copia del binario a `target/release/` y flag `--package dev-forge-gui`).

## [3.0.2] - 2026-12-13

### Added
- **Publicación automatizada de boxes en CLI y GUI (`dev-forge box publish`)**:
  - `--box-dir` pasa a ser opcional y utiliza automáticamente `box_out_dir` definido en `~/.dev-forge/config.toml` (con fallback seguro a `~/.dev-forge/boxes` si el disco externo no está montado).
  - Limpieza automática de particiones temporales `.box.part*` tras una subida exitosa a GitHub Releases (conservable opcionalmente con `--keep-parts`).
  - Nuevo botón **Publicar en GitHub** en la pestaña **Boxes** de `dev-forge-gui` (traducido a `es`, `en`, `zh`, `de` y `fr`).
- **Guía y soporte opcional de firma de código en Windows (SmartScreen)**:
  - Nueva documentación [`docs/WINDOWS_SIGNING.md`](docs/WINDOWS_SIGNING.md) detallando SignPath.io (gratis para Open Source), Microsoft Trusted Signing y certificados OV/EV.
  - Paso opcional de firma Authenticode (`azure/trusted-signing-action@v0.5`) en `.github/workflows/release.yml` para ejecutables `.exe` y `.msi` (inactivo por defecto hasta configurar secretos).
- **Aviso legal reforzado de evaluación de Windows en `README.md`** con atribución a `gusztavvargadr/windows-server-2022-standard-core`.

### Changed
- **Perfil de desarrollo ligero (`[profile.dev]`)**: configurado `debug = "line-tables-only"` en `Cargo.toml` para reducir el tamaño del directorio `target/` (~40–50%) manteniendo trazas con números de línea.

## [3.0.1] - 2026-12-13

### Added
- **Tarjeta dedicada de IDE Remoto (`dev-forge-cli ide`) en `dev-forge-gui`**:
  - Integración completa en la pestaña **Máquinas (VMs)** con selector de máquina (`forge-linux`, `forge-windows`, `forge-runner`), selector de perfil (`full`, `rust`, `python`, `cpp`, `web`), opción `--no-launch`, vista previa en vivo del comando CLI equivalente, instrucciones rápidas y guía detallada desplegable.
  - Persistencia no destructiva de `ide_profile` e `ide_no_launch` en `~/.dev-forge/config.toml` bajo `[gui]`.
- **Internacionalización (i18n) en `dev-forge-cli` sincronizada con la GUI**:
  - Nuevo módulo `crates/forge-cli/src/i18n.rs` con soporte para `es`, `en`, `zh`, `de` y `fr` (resolución `DEV_FORGE_LANG` → `LC_ALL` → `LANG` → `en`).
  - Localización del banner, etiquetas de log (`terminal.rs`: `AVISO`/`WARN`/`警告`/`WARNUNG`/`AVERTISSEMENT`, `ERROR`/`FEHLER`/`ERREUR`) y flujo completo de `ide.rs`.
  - Propagación automática de `DEV_FORGE_LANG` desde `dev-forge-gui` a los subprocesos de `dev-forge-cli`.
- **Scripts de grabación de demos con privacidad y guión oficial**:
  - Nuevos scripts `scripts/record-demo.sh` (Linux) y `scripts/record-demo.ps1` (Windows) con modo `clean-shell` (prompt anónimo `forge$ ` / `forge> ` sin usuario ni rutas personales) y optimización de GIFs con `ffmpeg` (`palettegen`/`paletteuse`).
  - Nuevo guión paso a paso [`docs/DEMO_SCRIPT.md`](docs/DEMO_SCRIPT.md) para grabar la CLI y la GUI.

### Fixed
- **Corrección de argumentos CLI al lanzar `VS Code Remote` desde la GUI**:
  - Sustitución de los argumentos inválidos (`--machine` / `-p <ruta>`) por el helper testeado `build_ide_args` (`ide <machine> --profile <profile> --project <ruta> [--no-launch]`).
- **Documentación y ortografía en `README.md`**:
  - Actualizada la sección `dev-forge ide` con la sintaxis y perfiles reales, añadida la galería visual de GIFs y corregidas erratas tipográficas.

## [1.0.0] - 2026-12-03

### Added
- **Interfaz gráfica de escritorio nativa `dev-forge-gui` (`egui` / `eframe`)**:
  - Implementación completa en Rust nativo sin dependencias de WebKit ni Node.js, siguiendo el contrato visual [`DESIGN.md`](DESIGN.md) y el estándar **Adaptive Context Toolbars** (barra universal Tier 1 + barra contextual dinámica Tier 2 + modo lienzo limpio con `F11`).
  - **4 vistas operativas**: *Compilar* (detección automática de stack/versión y tabla interactiva de artefactos en `dist/`), *Máquinas (VMs)* (`forge-linux`, `forge-windows`, `forge-runner`), *Boxes y almacenamiento* (soporte de carpetas externas y barras de uso de disco) y *Ajustes y diagnóstico* (con superficie `doctor` aislada).
  - **Dock inferior fijo y ejecución asíncrona**: estado en vivo con *spinner*, botón permanente de compilación (`F5`) y cancelación en caliente, y consola de salida redimensionable y maximizable con buffer circular FIFO de 2.000 líneas en memoria y volcado completo en `~/.dev-forge/logs/`.
  - **Instaladores y desinstaladores**: `install.sh` / `install.ps1` crean entrada de menú y acceso directo en el escritorio con el icono del yunque; `uninstall.sh` y `uninstall.ps1` permiten desinstalar en local o desde GitHub (`--purge` / `-Purge` opcional para `~/.dev-forge/`).
  - **Soporte multiidioma (i18n) con detección del sistema operativo**: diccionarios UTF-8 integrados para los 5 idiomas principales en informática: español (`es`), inglés (`en`), chino simplificado (`zh`), alemán (`de`) y francés (`fr`), con carga automática de fuente CJK de respaldo y persistencia no destructiva bajo `[gui]` en `~/.dev-forge/config.toml` (incluyendo soporte `--reset-config`).
  - **Identidad visual e iconos multiplataforma**: emblema minimalista de yunque con `</>` en RGBA transparente (`assets/icon.png` e `icon.ico` multi-resolución) integrado en la ventana, cabecera Tier 1, modal de ayuda contextual (`❔` / `F1`) y recursos `.exe` de Windows (`winres` en `forge-shim`, `forge-cli` y `forge-gui`).

### Fixed
- **Eliminación definitiva del bloqueo en `dev-forge tune` e `install.sh`**:
  - Corrección en `install_local_bin` (`crates/forge-cli/src/config.rs` y `dev_forge/config.py`) y limpieza previa de symlinks en `install.sh` (`rm -f`) para impedir que `cp -f` siguiera enlaces simbólicos hacia `target/release/` sobrescribiendo `dev-forge-cli` con el binario shim.
  - Guarda anti-recursión en `crates/forge-shim/src/main.rs` (`DEV_FORGE_SHIM_ACTIVE` y validación de inodo/ruta canónica en `find_binary`).
  - Sustitución de `System::new_all()` por refresco selectivo de CPU/RAM en `hardware.rs` y `doctor.rs`, lectura directa de `/etc/default/keyboard` antes de `localectl`, y `timeout` estricto en todas las invocaciones a `VBoxManage` y `vagrant`.
- **Resolución de boxes pre-compiladas en `Vagrantfile`**:
  - Ampliación de `resolve_box` para detectar automáticamente boxes instaladas con cualquiera de los prefijos locales (`olorinj/dev-forge-*`, `dev-forge/dev-forge-*`, `dev-forge-*` y `olorinj/forge-*`), evitando el fallback involuntario a imágenes base upstream (`bento/debian-12` / `gusztavvargadr/windows-server-2022-standard-core`) y la re-ejecución innecesaria de Ansible.

### Changed
- **Nomenclatura de binarios CLI y GUI portables**:
  - Ajuste de los nombres de artefactos CLI generados en `dist/` (Rust y Python) a `<app>-linux-amd64-cli` en Linux y `<app>-windows-amd64.exe` (sin sufijo `-cli`) en Windows.
  - Incorporación del sufijo `-portable` en los binarios GUI portables (`<app>-gui-portable-linux.x86_64` y `<app>-gui-portable-windows.x86_64.exe`), manteniendo intactos los nombres de instaladores (`.msi`, `.deb`, `.rpm`, `.AppImage`, `.dmg`).

### Added
- **Arquitectura CLI-First con Shim Launcher y Symlinks (Patrón Dual-Binary Launcher)**:
  - Reestructuración modular en Cargo Workspace multi-crate:
    - `crates/forge-shim`: Genera el binario raíz ultraligero `dev-forge` (< 500 KB, tiempo de arranque casi instantáneo y cero dependencias pesadas).
    - `crates/forge-cli`: Genera el binario CLI puro `dev-forge-cli` sin librerías gráficas ni dependencias de WebKit/GTK.
    - `crates/forge-gui`: Genera el binario de interfaz de escritorio `dev-forge-gui` modular y desacoplado (Tauri v2 / Wry).
  - Lanzador inteligente en `dev-forge`:
    - Enrutamiento transparente a `dev-forge-cli "$@"` ante cualquier subcomando (`box`, `build`, `compact`, `doctor`, `ide`, `menu`, `run`, `status`, `tune`, `up`, `halt`, `--help`, etc.).
    - Soporte para flags explícitos `--gui` (fuerza interfaz de escritorio) y `--cli` (fuerza interfaz de terminal).
    - Detección de entorno gráfico (`$DISPLAY`, `$WAYLAND_DISPLAY`, Windows/macOS): si se invoca sin argumentos en un entorno con pantalla, lanza `dev-forge-gui` si está instalado (con fallback amigable al CLI si no se ha compilado la GUI).
    - Detección de TTY: si se invoca sin argumentos en terminal interactivo sin entorno gráfico, lanza el menú interactivo TUI (`dev-forge-cli menu`), o `--help` si no es un terminal interactivo.
  - Subcomando `gui` en el CLI (`dev-forge-cli gui` y `dev-forge gui`) para lanzar la interfaz de escritorio desde el terminal.
  - Subcomando `menu` en el CLI (`dev-forge-cli menu`) para invocar directamente el selector TUI interactivo.
  - Actualización de los instaladores `install.sh` e `install.ps1` para desplegar y enlazar los tres binarios (`dev-forge`, `dev-forge-cli` y `dev-forge-gui`) con creación de symlinks en `~/.local/bin/` y `/usr/local/bin/`.
  - Desacoplamiento de CI/CD en `.github/workflows/release.yml`: job `build-cli` hermético y rápido para el CLI y Shim por defecto, y job independiente `build-gui` con paquetes del sistema para la GUI.

- **Creación por defecto de discos VDI y migración automática en `dev-forge up`**:
  - Detección automática del formato de disco al crear/levantar máquinas virtuales (`FORGE-*`).
  - Si la máquina virtual es creada desde una base box estándar en formato `.vmdk`, `dev-forge` migra de forma transparente el medio a formato nativo `.vdi` y lo reasocia al controlador SATA, garantizando compatibilidad total con compactación y optimización desde el primer día.
- **Detección inteligente y fallback interactivo de unidades de red en staging**:
  - Identificación explícita de sistemas de archivos de red (`cifs`, `smbfs`, `nfs`, `sshfs`, `davfs`, `afs`) en Rust y Python.
  - Exclusión de unidades de red de la selección primaria automática en favor del almacenamiento local (NVMe > SSD > USB).
  - Fallback interactivo si no existe suficiente espacio en almacenamiento local pero hay una unidad de red montada con espacio: el sistema alerta al usuario y le solicita confirmación antes de usarla.
- **Control de Crecimiento y Compactación de Discos Virtuales (`dev-forge compact`)**:
  - Implementación con paridad dual en Python (`dev_forge.compact`) y Rust (`crates/forge-cli/src/compact.rs`) del nuevo subcomando `dev-forge compact [forge-linux | forge-windows | forge-runner | all]`.
  - Configuración preventiva continua de soporte TRIM/Discard y SSD en VirtualBox (`--nonrotational on` y `--discard on`) en el controlador SATA de `Vagrantfile` para todas las VMs.
  - Ciclo de vida proactivo: si la VM objetivo está apagada, se arranca temporalmente (`vagrant up`) para ejecutar limpieza profunda interna de cachés de compilación intermedias (`/tmp/cargo-target`, `/tmp/go-cache`, `/tmp/build`, journals de systemd) y descarte de sectores (`fstrim` en Linux y `sdelete -z` en Windows) antes de apagarla de nuevo.
  - Conversión transparente e in-place de discos VMDK a VDI para VMs existentes (`VBoxManage clonemedium disk ... --format VDI`) reasociando el disco al puerto SATA y liberando el medio VMDK original para permitir la compactación física con `VBoxManage modifymedium --compact`.
  - Motor inteligente de selección de almacenamiento de staging (Storage Tiering): si el disco de la VM no cuenta con capacidad suficiente (evitando errores `VERR_DISK_FULL`), el orquestador clasifica y selecciona automáticamente la unidad montada más rápida con espacio libre y permisos de escritura de usuario (NVMe > SSD SATA > MMC > HDD/USB) para alojar temporalmente el clon y compactarlo antes de reubicarlo.
  - Purga preventiva de auxilio: si ninguna unidad dispone del espacio requerido antes de clonar, el sistema elimina automáticamente artefactos temporales y cachés de compilación en `~/.dev-forge/boxes` y `~/.dev-forge/cache` para recuperar espacio de host.
  - Espera interactiva de montaje de almacenamiento externo: si tras la purga preventiva aún no hay espacio suficiente, el CLI pausa la ejecución e indica al usuario que conecte o monte una unidad externa (HDD/SSD USB), reescaneando automáticamente tras pulsar `[ENTER]`.
  - Soporte para ruta de staging explícita mediante el flag `--staging-dir <DIR>` y la variable de entorno `FORGE_STAGING_DIR`.
  - Omisión limpia de máquinas virtuales no creadas o sin disco asignado en VirtualBox (como `forge-runner`) al ejecutar `dev-forge compact all`.
  - Restauración automática del estado de energía inicial tras completar la compactación física en el host.
- **Unificación Universal de la Experiencia CLI Multiplataforma**:
  - Homogeneización total de la sintaxis `dev-forge <subcomando>` en Linux, macOS y Windows, eliminando la discrepancia de invocar `.\bin\dev-forge.ps1` en entornos Windows.
  - Optimización de `bin/dev-forge.cmd` para detectar y ejecutar directamente el binario nativo compilado en Rust (`target\release\dev-forge.exe`), evitando sobrecargas de PowerShell.
  - Registro automático del alias global `dev-forge` en el `$PROFILE` de PowerShell en `install.ps1`, `dev-forge tune` y `dev-forge install-bin`.

### Fixed
- **Detección de Unidades Externas y Rutas con Espacios en Storage Tiering**:
  - Corrección del filtrado de rutas de sistema (`SYSTEM_MOUNTS`): adición de regla de admisión explícita para puntos de montaje de usuario y rutas base en `/run/media`, `/media`, `/Volumes` y `/mnt`, evitando que unidades USB automontadas por systemd/udisks2 fueran descartadas como directorios de sistema.
  - Corrección del parser de pares clave-valor de `lsblk` en Rust (`crates/forge-cli/src/storage.rs`) para procesar correctamente cadenas delimitadas por comillas con espacios en la ruta (ej. `/run/media/olorinj/WD Elements AE`).
  - Detección precisa de transporte de bus USB en Linux mediante inspección sysfs (`/sys/block/<disco_base>`), pasando el identificador de dispositivo de bloque real (`disk.name()`) en Rust.
  - Incorporación del nivel de velocidad Tier 70 para unidades de estado sólido externas conectadas por USB (USB SSD), diferenciándolas de discos duros mecánicos externos (Tier 20).
  - Emisión de avisos informativos de progreso durante el copiado cross-filesystem de imágenes VDI de gran tamaño entre unidades físicas distintas.
  - Discriminación estricta de puntos de montaje genuinos mediante `os.path.ismount` en Python y `sysinfo::Disks` en Rust.

### Changed
- **Normalización Lingüística y Tipográfica de Banners e Interfaz (Sentence Case)**:
  - Reemplazo del lema anglicizado en Title Case por la denominación en español en tipo oración: «Forja de compilación offline multilenguaje» en los banners de bienvenida de Rust (`terminal.rs`) y Python (`banner.py`).
  - Homogeneización a estilo oración de los encabezados y opciones del menú interactivo CLI (`dev_forge/menu.py` y `crates/forge-cli/src/menu.rs`).
  - Normalización en español y estilo oración del informe de finalización de compilación («Informe de ejecución de compilación dev-forge», «Tipo de proyecto», «Plataforma de destino», «Componente o tipo», «Modo o perfil», «Duración total», «Resultado final: Éxito» y «Artefactos generados»).
  - Normalización del encabezado de diagnóstico en `dev-forge doctor` («Diagnóstico del entorno multiplataforma»).
- **Documentación Operativa Universal (`README.md` y Guías)**:
  - Eliminación de encabezados específicos de plataforma y prefijos de ruta en bloques de código; todas las secciones operativas (`build`, `status`, `up`, `halt`, `ssh`, `test-vm`, `doctor`, `clean-cache`, `compact`, `ide`, `runner`) documentan exclusivamente la sintaxis universal `dev-forge`.
  - Actualización de `docs/vagrant-boxes-guide.md` con la arquitectura de prevención y compactación de almacenamiento.

### Added
- **Informe Resumen Estructurado de Compilación (`DEV-FORGE BUILD EXECUTION REPORT`)**:
  - Salida formateada y coloreada al término de cada compilación (`dev-forge build`), desglosando proyecto, versión semver detectada, sanitización WiX, destino, componente, perfil y cronometraje preciso de ejecución.
  - Censo inteligente y diferencial de artefactos en `dist/` antes y después de compilar, clasificando entradas por tipo (`[PKG]`, `[GUI]`, `[BIN]`, `[TEST]`) con tamaño formateado en KiB/MiB/GiB y conteo total de artefactos nuevos/actualizados.
- **Boxes Oficiales Pre-Horneadas y Scripts de Reconstrucción Autónoma**:
  - Scripts de reconstrucción desatendida `scripts/rebuild-linux-box.sh`, `scripts/rebuild-windows-box.sh` y `scripts/rebuild-runner-box.sh`.
  - Purgado atómico de carpetas huérfanas en VirtualBox (`/mnt/data/virtualbox/<vm>` y `/DEV-FORGE/<vm>`) para prevenir colisiones `VERR_ALREADY_EXISTS`.
  - Saneamiento y hardening guest: bloqueo permanente de actualizaciones automáticas (APT masked, Windows Update Group Policy), purga estricta de kernels antiguos (1 único kernel activo) y preservación de claves inseguras oficiales de Vagrant para arranque instantáneo.
  - Artefactos verificados y empaquetados en `dist/boxes/`: `dev-forge-linux-v1.0.0.box` (2,4 GB), `dev-forge-windows-v1.0.0.box` (9,0 GB) y `dev-forge-runner-v1.0.0.box` (1,3 GB), acompañados de sumas criptográficas SHA-256 e informes diagnósticos.
- **Resolución Directa de Visual Studio Build Tools 2022**:
  - Descarga directa del instalador oficial `vs_buildtools.exe` desde `https://aka.ms/vs/17/release/vs_buildtools.exe` en `provision/ansible/windows.yml`, solventando el error de salida 5008 ocasionado por el bootstrapper obsoleto de Chocolatey.
- **Modo de Empaquetado `single` y Aceleración `--no-bundle` (`dev-forge build --package single`)**:
  - Incorporación del subvalor `single` en `--package` y de la opción `[4] Binario único puro (Solo ejecutable con versión explícita, sin bundles)` en el menú interactivo CLI.
  - Inyección automática del flag `--no-bundle` en `cargo tauri build` y `@tauri-apps/cli` en los modos `single` y `bin` para Linux y Windows, reduciendo sustancialmente los tiempos de compilación al evitar generar bundles innecesarios.
  - Salida limpia de 1 solo fichero en `dist/` (`<app>-<component>-<version>-<target>.<ext>`) sin duplicado canónico redundante ni instaladores auxiliares en modo `single`.
- **Subagente Universal y Rol de Documentación (`documentation-specialist`)**:
  - Definición del rol transversal `.agents/roles/common/documentation-specialist.md` y registro en `.agents/AGENTS.md` para mantener la sincronización continua de changelogs, READMEs, arquitectura y diagramas Mermaid.
  - Registro de `documentation-specialist` en el catálogo de subagentes y matriz de disparo de `docs/subagents.md`.
- **Orquestación Aislada de CI/CD Runner (`dev-forge runner`)**:
  - Definición de la máquina virtual dedicada `forge-runner` en `Vagrantfile` (`bento/debian-12` + Docker Engine + GitLab Runner).
  - Script de aprovisionamiento idempotente `provision/runner/setup-runner.sh` con creación de swapfile de 2GB para pases intensivos de compilación.
  - Subcomandos en CLI (`dev-forge runner <up|halt|status|ssh|register|start-gitlab>`) implementados con paridad dual en Rust y Python.
  - Utilidades automatizadas en el guest para registro de runner (`/usr/local/bin/register-runner`) y servidor GitLab CE local para pruebas CI 100% offline (`/usr/local/bin/start-gitlab-server`).
- **Instaladores Universales en 1 Línea (`install.sh` e `install.ps1`)**:
  - Instalación desatendida multiplataforma mediante `curl | bash` en Linux/macOS e `irm | iex` en Windows PowerShell.
  - Auto-detección de arquitecturas (`x86_64` y `aarch64` Apple Silicon).
  - Configuración automática del `$PATH` de usuario en `.bashrc`, `.zshrc` y en el Registro de Windows (`HKCU\Environment\Path`) sin requerir privilegios de administrador.
  - Generación de wrappers auxiliares (`dev-forge.cmd`) para interoperabilidad inmediata en cualquier terminal de Windows.
- **Workflow de Release Multiplataforma (`.github/workflows/release.yml`)**:
  - Compilación automatizada de binarios nativos independientes para `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`, `x86_64-apple-darwin` y `aarch64-apple-darwin` con empaquetado comprimido y checksums SHA-256.
- **Documentación y Diagramas Multi-Nodo**:
  - Actualización de los diagramas Mermaid en `README.md` y `docs/architecture.md` incorporando la topología de 3 nodos virtuales (`forge-linux`, `forge-windows`, `forge-runner`).
  - Nuevas secciones operativas en `README.md` y `docs/gitlab-ci-runner.md` para el control integral de runners desde CLI.

### Fixed
- **Protección Anti-Bloqueo en Invocaciones de VirtualBox**:
  - Inyección de salvaguardas con timeout (2 segundos) en consultas a `VBoxManage` (`doctor`, `hardware` y `vagrant`) para evitar bloqueos indefinidos en entornos donde el daemon VBoxSVC no responde o está aislado.
- **Detección Segura de Carpeta Almacén de Máquinas Virtuales**:
  - Filtrado estricto de puntos de montaje de sistema (`/bin`, `/boot`, `/etc`, `/usr`, `/var`, etc.) en `detect_optimal_vbox_folder()` para garantizar que la carpeta de almacenamiento de VMs recaiga siempre en rutas de usuario seguras o particiones de datos válidas.

## [0.2.0] - 2026-10-24

### Added
- **Asistente Interactivo de Compilación en 4 Pasos (`dev-forge build`)**:
  - Asistente guiado por consola con selección inteligente de proyecto (inspección de `$PWD` o historial MRU de los últimos 5 proyectos en `~/.dev-forge/recent_projects.json` con soporte de `~`), componente (CLI, GUI, All, Tests), destino (Linux, Windows, macOS, All), formato (binarios, instaladores o ambos) y perfil (Release vs Testing/Debug).
- **Compilación de Artefactos de Prueba (`dev-forge build --test`)**:
  - Soporte para compilar suites de prueba y test runners nativos de forma aislada en máquinas virtuales para validación headless.
- **Convenio Universal de Nombres Versionados y Canónicos**:
  - Salida dual en `dist/` depositando binarios canónicos (`<app>-<component>-<target>.<ext>`) y versionados (`<app>-<component>-<version>-<target>.<ext>`) en todas las plataformas.
- **Ejecución Fuera del Árbol e Instalación de Usuario (`dev-forge install-bin`)**:
  - Enlace simbólico o copia en `~/.local/bin/dev-forge` sin requerir `sudo`.
  - Operación desacoplada desde cualquier ruta del host sin polución de directorios.
- **Contenedorización Dinámica de macOS Cross-Compilation (`osxcross`)**:
  - Fallback automático que genera y construye dinámicamente una imagen Docker basada en `crazymax/osxcross:latest-ubuntu` para compilar targets Darwin (`x86_64-apple-darwin` y `aarch64-apple-darwin`) en `forge-linux`.
- **Elevación Automática de Cuota de Memoria WinRM (8192 MB)**:
  - Configuración previa automática de `MaxMemoryPerShellMB = 8192` antes de ejecutar compilaciones complejas en Windows Server Core.
- **Sincronización Automática de Versión desde Ramas Git**:
  - Inferencia y propagación de versión semver a partir de ramas activas (`feature/v2.0.1` -> `2.0.1`) cuando el manifiesto del proyecto cliente carece de versión explícita.

### Changed
- **Aprovisionamiento Mínimo con Ansible**:
  - Migración del aprovisionamiento de Vagrant hacia playbooks de Ansible optimizados y mínimos para reducir huella de memoria en VMs.
- **Enrutamiento Multi-Crate para Aplicaciones de Escritorio (Tauri v2)**:
  - Detección explícita de `src-tauri/Cargo.toml` para compilar exclusivamente con `--manifest-path src-tauri/Cargo.toml` al seleccionar componente GUI.

### Fixed
- **Bloqueos de `vboxsf` con Frontends Web (Vite / Esbuild) en Windows Guest**:
  - Staging automático del código fuente web a almacenamiento volátil nativo (`$env:TEMP\build_ui`), compilación con `npm run build` y sincronización de artefactos compilados (`dist/`) de vuelta al workspace compartido.
- **Conflicto de Recursos de Windows (`winres` vs `tauri-build`)**:
  - Inyección de `$env:DISABLE_WINRES = '1'` y `$env:NO_STRIP = 'true'` en compilaciones de Tauri para Windows.
- **Invariante Criptográfico Anti-Colisión (CLI vs GUI)**:
  - Cálculo de hash SHA-256 del ejecutable CLI para verificar que ningún binario GUI cosechado coincida con el CLI. Detención inmediata con código de salida 1 ante ausencia de GUI real.
- **Aislamiento de Estado de Vagrant (`VAGRANT_DOTFILE_PATH`)**:
  - Exportación estricta de `VAGRANT_CWD` y `VAGRANT_DOTFILE_PATH` hacia la raíz de DevForge, resolviendo el error `The machine with the name 'forge-linux' was not found configured for this Vagrant environment` al ejecutar desde rutas externas.
- **Agotamiento de Tmpfs y Sanitización de Ramas en Linuxdeploy**:
  - Aplicación de `APPIMAGE_EXTRACT_AND_RUN=1` y `NO_STRIP=1` en AppImages de Linux y sanitización de caracteres en nombres de ramas.

## [0.1.0] - 2026-10-19

### Added
- **Multi-Platform Diagnostic Doctor (`dev-forge doctor`)**:
  - Implemented comprehensive pre-flight diagnostic suite across Linux, Windows, and macOS inspecting CPU hardware virtualization (Intel VT-x / AMD-V), host RAM, free disk space on VM target volumes, VirtualBox CLI, Vagrant, forwarded ports (2222, 55985), and OS kernel modules (`vboxdrv`, `/dev/kvm`).
  - Available across both native Rust CLI (`crates/forge-cli/src/doctor.rs`) and pure Python engine (`dev_forge/doctor.py`).
- **Persistent Host Compiler Cache & Cache Pruning (`dev-forge clean-cache`)**:
  - Synced host directory `~/.dev-forge/cache` into guests (`/forge-cache` on Linux, `C:\forge-cache` on Windows) providing shared caching for Cargo (`registry`), Go (`pkg/mod`), Pip (`cache`), and Gradle.
  - Implemented `dev-forge clean-cache` (with optional `--subsystem` selector) to measure and prune cached artifacts on demand.
- **Instant Boot & Storage Efficiency with Linked Clones**:
  - Enabled `vb.linked_clone = true` in `Vagrantfile` for both `forge-linux` and `forge-windows`, reducing initial instance creation time from minutes to seconds and dropping host disk footprint from ~25 GB to ~2-3 GB per VM.
- **Automated Windows Packaging Engine (Inno Setup & WiX MSI)**:
  - Automatically compiles standalone `.exe` binaries into Inno Setup installers (`<app>-setup.exe` with solid `lzma2` compression) and corporate Windows Installer packages (`<app>.msi` via WiX Toolset v3.14 `candle.exe` and `light.exe`) deposited directly into `dist/`.
  - Implemented in `provision/windows/package-artifacts.ps1` and triggered seamlessly across both Rust CLI (`crates/forge-cli/src/vagrant.rs`) and Python engine (`dev_forge/vagrant.py`).
  - Added WiX Toolset (`candle.exe`, `light.exe`) and Inno Setup (`ISCC.exe`) assertions to `provision/windows/health-check.ps1` (12/12 checks passing).
- **Universal Application Icon Discovery & Binding**:
  - Auto-detects project icons (`.ico` or `.png`) across prioritized standard locations (`assets/`, `icons/`, `src-tauri/icons/`, `resources/`, workspace root).
  - Implemented `provision/windows/convert-icon.py` providing automatic multi-resolution PNG-to-ICO conversion fallback (`16x16` up to `256x256`) when only PNG images exist.
  - Automatically binds discovered icons to Inno Setup installers (`SetupIconFile`, `{app}\app.ico`, and desktop/start-menu shortcuts).
  - Automatically binds discovered icons to WiX MSI packages (`<Icon Id="AppIcon">`, `ARPPRODUCTICON` registry for Windows Programs & Features, and advertised shortcuts).
  - Injects `--icon` CLI parameter automatically into PyInstaller compilation passes.
- **Native Rust Orchestrator CLI (`dev-forge`)**:
  - Implemented standalone, type-safe Rust binary in `crates/forge-cli` replacing ~1,150 lines of duplicate shell scripts.
  - Subcommands: `tune`, `status`, `up`, `halt`, `provision`, `ssh`, `build`, `test-vm`, and `completions`.
  - Native shell completion generator for Bash, Zsh, Fish, and PowerShell (`dev-forge completions <shell>`).
  - Cross-platform 7-bit ASCII banner and Win32 ANSI console initialization.
- **Dynamic Hardware Sizing & Profile Relocation**:
  - Auto-evaluates host physical CPU cores, logical threads, RAM, keyboard layout, and storage devices.
  - Relocated configuration out of workspace root into dedicated user profile directory `~/.dev-forge/` (`config.toml` and synchronized `forge-host.env`).
  - Strict host memory protection with adaptive tier sizing (4096 MB for 16 GB hosts, leaving $>11\text{ GB}$ headroom for host desktop and IDE).
- **Virtual Machine Mutual Exclusion**:
  - Automatic mutual exclusion for hosts with $\le 16\text{ GB}$ RAM in `crates/forge-cli/src/vagrant.rs`.
  - Transparently and gracefully halts the sibling VM (`vagrant halt <sibling>`) before starting the requested machine to prevent kernel OOM-killer invocations.
- **Debian 12 Headless Build Node (`forge-linux`)**:
  - Modular shell provisioning scripts (`00-base.sh` to `60-macos-cross.sh`).
  - 4-level optimization suite (`optimize-level2-recommended.sh`) tuning sysctl kernel buffers, tmpfs 2GB on `/tmp`, `mold` linker, and `sccache 0.8.2`.
  - Comprehensive automated guest health-check validation (`provision/linux/health-check.sh`, 12/12 checks passing).
- **Windows Server 2022 Standard Core Build Node (`forge-windows`)**:
  - Headless server core virtualization profile (`gusztavvargadr/windows-server-2022-standard-core`).
  - Multi-level optimization suite (`optimize-level2-recommended.ps1`) configuring Windows Defender compilation exclusions, filesystem optimizations, and WinRM quotas.
  - Automated guest health-check validation (`provision/windows/health-check.ps1`, 9/9 checks passing).
- **Pure Python Orchestrator Engine (`dev-forge.py` & `dev_forge/`)**:
  - Modular Python package achieving 100% subcommand and behavioral parity with the native Rust CLI (`dev_forge/cli.py`, `config.py`, `hardware.py`, `detector.py`, `vagrant.py`, `banner.py`).
  - Zero-dependency execution on host Python 3.10+ with cross-platform Win32/POSIX resource evaluation.
  - Transparent fallback integrated into `bin/dev-forge` (Bash) and `bin/dev-forge.ps1` (PowerShell with UTF-8 BOM).
  - Standalone entrypoint `dev-forge.py` and package runner `python -m dev_forge`.
  - Comprehensive unit test suite in `tests/test_dev_forge.py`.
- **Universal Multi-Language Verification Suite (`HashForge`)**:
  - Reference implementation in `examples/hashforge/` verifying toolchain health with deterministic SHA-256 and MD5 test vectors across Rust, Python, Go, Node, Java, and C/C++.
  - Dual-shell test harnesses (`test.sh` and `test.ps1`).
  - Documented full-matrix execution commands (`all all`, per-language, and per-target) in the main `README.md`.

### Changed
- **Purge of Android Toolchain & Mobile Scope**:
  - Purged Android Command-line Tools, SDK, and licenses from guest provisioning (`provision/linux/50-java.sh`) to optimize storage and host memory headroom.
  - Removed Android target and test matrix from `examples/hashforge/` (7 active desktop/backend ecosystems verified 7/7).
- **Windows MSVC Build Tools Provisioning**:
  - Upgraded [`provision/windows/10-msvc.ps1`](provision/windows/10-msvc.ps1) to install official Visual Studio 2022 C++ Build Tools (`visualstudio2022buildtools` with `Microsoft.VisualStudio.Workload.VCTools`), providing `cl.exe`, `link.exe`, and the Windows SDK.
  - Added `ninja v1.13.2` to baseline Windows provisioning in [`provision/windows/00-base.ps1`](provision/windows/00-base.ps1).
- **Headless Cryptographic Portability**:
  - Decoupled `gui` (`eframe`/OpenGL) feature in `examples/hashforge/rust/Cargo.toml` (`default = []`), eliminating `0xC0000135` (`STATUS_DLL_NOT_FOUND`) on Windows Server Core while preserving optional GUI capabilities.

### Fixed
- **Host Memory Starvation & Kernel OOM**:
  - Diagnosed concurrent VM execution on 15 GB host and fixed memory allocation policy to prevent host OOM killer kills on `VBoxHeadless`.
  - Formatted 16 GB high-speed swapfile on NVMe (`/mnt/data/swapfile`).
- **Windows VirtualBox Network Driver**:
  - Replaced VirtIO network adapter with native Intel PRO/1000 MT adapter for `forge-windows` to eliminate lack of in-box VirtIO drivers in Windows Server 2022.
- **Storage Controller Identifier**:
  - Fixed storage controller name from `"SATA"` to `"SATA Controller"` for VirtualBox storage attachment in `Vagrantfile`.
- **Dynamic Workspace Shared Folder Mounting**:
  - Resolved `Protocol error` (`EPROTO`) by adding pre-unmount sequence inside guests and transient shared folder attachment (`\\VBoxSvr\workspace` mapped to `C:\workspace` on Windows and `/workspace` on Linux).
  - Ensured WinRM commands in `dev-forge build` and `dev-forge test-vm` execute via PowerShell (`-s powershell -c`).

### Security
- **Air-Gapped & 100% Offline Compilation**:
  - All compiler passes run locally within guest VMs without pulling remote dependencies during build phases.
  - Target output directories isolated inside guests (`/tmp/cargo-target`, `C:\target`) and final artifacts deposited strictly into client `dist/`.

