# Arquitectura del sistema - `dev-forge`

`dev-forge` es una plataforma desacoplada de virtualización y compilación cruzada multi-lenguaje concebida para ejecutar compilaciones limpias e independientes del host (100% offline).

## 1. Diagrama de arquitectura global

```mermaid
flowchart TD
    subgraph Host["Máquina Anfitriona (Host Linux / Windows / macOS)"]
        User["Usuario / Desarrollador"] --> Shim["dev-forge (forge-shim)"]
        Shim -->|"Sin args / GUI"| GUI["dev-forge-gui (egui)"]
        Shim -->|"Subcomandos / TTY"| CLI["dev-forge-cli (forge-cli)"]
        GUI -->|"Subproceso CLI"| CLI
        CLI --> Detector["Motor de Detección (Rust/egui/Tauri/Go/Java/Py/C++/Web)"]
        CLI --> VBoxFacade["Fachada unificada vbox.rs (OnceLock + timeouts)"]
        CLI --> VagrantHost["Vagrant Host Engine (Vagrantfile embebido)"]
    end

    subgraph Proyectos_Clientes["Proyectos Clientes Externos"]
        RustP["Rust CLI / egui / Tauri"]
        JavaP["Java (Gradle / Maven)"]
        PyP["Python (Scripts / PyInstaller / Nuitka)"]
        GoP["Go (CLIs / Microservicios)"]
    end

    subgraph Forja["dev-forge Runtime"]
        Agents[".agents -> /home/olorinj/DEV/.agents/"]
        
        subgraph VM_Linux["forge-linux (Debian 12)"]
            L_Base["Toolchain Base (GCC, Clang, Mold, LLD, Fuse3)"]
            L_Rust["Rustup (GNU + Musl + Darwin targets) + Tauri"]
            L_Java["OpenJDK 21 LTS + Gradle"]
            L_Py["Python 3.12 + UV + PyInstaller + Nuitka"]
            L_Go["Go 1.23.2 Toolchain"]
            L_Node["Node.js 20 LTS + Corepack (pnpm, yarn)"]
            L_Mac["Docker + osxcross + dmgbuild + rcodesign"]
        end

        subgraph VM_Win["forge-windows (Windows Server 2022 Core)"]
            W_MSVC["Visual Studio 2022 (MSVC + Windows SDK)"]
            W_Rust["Rust MSVC Toolchain (x86_64-pc-windows-msvc)"]
            W_Java["OpenJDK 21 LTS + Gradle Windows"]
            W_PyGo["Python 3.12 (PyInstaller + Nuitka) + Go Toolchain"]
            W_Pack["WiX Toolset v3/v4 (.msi) + InnoSetup (-setup.exe)"]
        end

        subgraph VM_Runner["forge-runner (Debian 12)"]
            R_Docker["Docker Engine (docker.io)"]
            R_Agent["GitLab Runner Agent"]
            R_Local["(Opcional) GitLab CE local (:8080)"]
        end
    end

    Detector -->|"Detecta tipo"| Proyectos_Clientes
    VagrantHost -->|"Monta en /workspace"| VM_Linux
    VagrantHost -->|"Monta en c:\\workspace"| VM_Win
    VagrantHost -->|"Ejecuta pipelines en"| VM_Runner

    VM_Linux -->|"Deposita binarios"| Dist["dist/ (del proyecto cliente)"]
    VM_Win -->|"Deposita binarios"| Dist
```

---

## 2. Flujo de compilación desacoplada (100% offline)

```mermaid
sequenceDiagram
    autonumber
    actor Dev as Desarrollador
    participant CLI as dev-forge CLI
    participant VBox as VirtualBox / Vagrant
    participant VM as VM (Linux o Windows)
    participant Client as Proyecto Cliente

    Dev->>CLI: dev-forge build -p /ruta/al/proyecto -t all
    CLI->>Client: Inspecciona ficheros (Cargo.toml, build.gradle, pyproject.toml, go.mod)
    CLI->>CLI: Determina tipo de proyecto y comando de compilación
    CLI->>VBox: Setea FORGE_WORKSPACE=/ruta/al/proyecto y arranca VM
    VBox->>VM: Monta proyecto en /workspace (Linux) o c:\workspace (Windows)
    CLI->>VM: Ejecuta compilación nativa en entorno aislado
    VM->>Client: Escribe ejecutables resultantes en dist/
    CLI->>VBox: Detiene la VM (si no se indicó --keep-vm)
    CLI-->>Dev: Notifica finalización exitosa
```

---

## 3. Workspace de 3 Crates, Runtime Autónomo y Fachada `VBoxManage`
1. **Arquitectura CLI-First con Shim (`crates/forge-shim`, `crates/forge-cli`, `crates/forge-gui`)**:
   - `dev-forge` (`forge-shim`) actúa como lanzador nativo ligero: abre la interfaz gráfica `dev-forge-gui` cuando se invoca sin argumentos en sesión gráfica, y delega cualquier subcomando o sesión headless a `dev-forge-cli`.
2. **Runtime Standalone (`Vagrantfile` embebido)**:
   - `dev-forge-cli` embebe el `Vagrantfile` canónico en el binario y lo extrae a `~/.dev-forge/runtime/Vagrantfile` con bloques `vm.provision` protegidos por `File.exist?`, permitiendo operar en instalaciones binarias sin el repositorio fuente.
3. **Fachada Unificada `VBoxManage` (`crates/forge-cli/src/vbox.rs`)**:
   - Centraliza el descubrimiento multiplataforma (`PATH`, `%VBOX_MSI_INSTALL_PATH%`, `%VBOX_INSTALL_PATH%`, `Program Files`, `/Applications/VirtualBox.app`, `/usr/bin`) con caché `OnceLock`, timeouts anti-deadlock en Linux y comprobación de versión `>= 7`.
4. **Ciclo de vida CRUD completo e IDE Remoto**:
   - Comandos `dev-forge destroy`, `dev-forge box remove`, `dev-forge box publish` (con división `< 2 GB` y limpieza automática de `.part*`), carpeta configurable `box_out_dir`, y auto-montaje transitorio de `/workspace` al lanzar `dev-forge ide`.
5. **Host inmutable y cero polución**: Las dependencias temporales y archivos intermedios de compilación se procesan dentro de la VM, manteniendo el proyecto cliente limpio.

---

## 4. Optimizaciones de rendimiento y virtualización

Para garantizar compilaciones a máxima velocidad de I/O y red, la arquitectura incorpora los siguientes mecanismos:

### 4.1 Red con VirtIO
- En la máquina Linux (`forge-linux`), la tarjeta de red NAT principal está configurada con `--nictype1 virtio`.
- Esto reduce drásticamente la sobrecarga de interrupciones del kernel emuladas y acelera la descarga de dependencias externas (crates de crates.io, paquetes npm, módulos Go).

### 4.2 Caché de I/O del anfitrión en controladoras SATA
- Las controladoras de almacenamiento SATA tanto en `forge-linux` (`SATA Controller`) como en `forge-windows` (`SATA`) tienen activado `--hostiocache on`.
- Permite que VirtualBox aproveche la memoria RAM y la caché del sistema operativo anfitrión para operaciones asíncronas de lectura/escritura en disco.

### 4.3 Desacoplamiento de directorios de compilación del sistema compartido (`vboxsf`)
- Las carpetas compartidas de VirtualBox (`vboxsf`) sufren de alta latencia y contención de bloqueos con miles de archivos pequeños temporales (como los generados por `cargo` o `npm`).
- `dev-forge` redirige automáticamente los directorios de compilación a los sistemas de archivos nativos de cada máquina virtual:
  - **Linux**: `CARGO_TARGET_DIR=/tmp/cargo-target` (en disco rápido ext4 con linker ultrarrápido `mold`).
  - **Windows**: `CARGO_TARGET_DIR=C:\target` (en disco nativo NTFS).
- Al finalizar la compilación, únicamente los binarios y librerías finales (`.exe`, `.dll`, ejecutables ELF, `.so`) son copiados al directorio `dist/` montado en el host.

### 4.4 Empaquetado automático y vinculación de iconos (Windows)
- Tras depositar los ejecutables en `dist/`, el script [`provision/windows/package-artifacts.ps1`](../provision/windows/package-artifacts.ps1) se dispara automáticamente:
  - **Detección de iconos**: Busca `.ico` en rutas estándar (`assets/`, `icons/`, `src-tauri/icons/`, `resources/`, raíz). Si solo existe un `.png`, ejecuta [`provision/windows/convert-icon.py`](../provision/windows/convert-icon.py) para generar un `.ico` multicapa (`16x16` a `256x256`) sin intervención del usuario.
  - **Inno Setup (`<app>-setup.exe`)**: Genera el manifiesto `.iss`, compila con `ISCC.exe`, aplica `SetupIconFile`, instala el `.ico` en `{app}` y asocia los accesos directos.
  - **WiX Toolset (`<app>.msi`)**: Genera el archivo `.wxs` con GUIDs deterministas, compila con `candle.exe` y enlaza con `light.exe -sval -spdb`, registrando la propiedad `ARPPRODUCTICON` para el panel de desinstalación de Windows y accesos directos.
  - **Compiladores (PyInstaller)**: Inyecta dinámicamente `--icon <ruta_ico>` en la generación del binario principal.

### 4.5 Clones enlazados (`linked_clone = true`) para ahorro de disco e instanciación rápida
- Ambas máquinas virtuales (`forge-linux` y `forge-windows`) tienen habilitada la directiva `vb.linked_clone = true` en el `Vagrantfile`.
- En lugar de clonar un disco virtual completo de 25-30 GB para cada VM, VirtualBox crea discos diferenciales copy-on-write basados en la imagen maestra (`base box`).
- **Beneficios**:
  - Tiempo de creación o recreación de la máquina virtual reducido de 5-10 minutos a menos de 10 segundos.
  - Ocupación en disco reducida de ~25 GB a ~2-3 GB por máquina virtual.

### 4.6 Caché persistente de compiladores en el anfitrión (`~/.dev-forge/cache`)
- Para evitar descargas repetitivas de paquetes y módulos de terceros entre compilaciones de diferentes proyectos o reinicios de máquinas virtuales, `dev-forge` monta `~/.dev-forge/cache` como volumen compartido:
  - **Linux**: Montado en `/forge-cache` (`CARGO_HOME=/forge-cache/cargo`, `GOMODCACHE=/forge-cache/go/pkg/mod`, `PIP_CACHE_DIR=/forge-cache/pip`, `GRADLE_USER_HOME=/forge-cache/gradle`).
  - **Windows**: Montado en `C:\forge-cache`.
- Los artefactos intermedios activos permanecen aislados en discos rápidos locales (`/tmp/cargo-target`, `C:\target`) para evitar bloqueos de red `vboxsf`, mientras que las descargas de paquetes se benefician de la persistencia en el host.
- El usuario puede purgar la caché en cualquier momento mediante `dev-forge clean-cache [--subsystem <nombre>]`.

### 4.7 Omisión de FUSE para AppImages y paquetes de Tauri en Linux sin entorno gráfico
- En compilaciones para Linux (`forge-linux`), el empaquetado de Tauri invoca internamente `linuxdeploy` para generar paquetes `.AppImage`. Dado que `linuxdeploy` es a su vez un ejecutable AppImage, su ejecución en entornos virtualizados headless o contenedores falla si requiere montar `/dev/fuse`.
- `dev-forge` inyecta automáticamente:
  - `export APPIMAGE_EXTRACT_AND_RUN=1`: Fuerza a los AppImages a auto-extraerse en `/tmp` y ejecutarse directamente sin requerir llamadas al sistema de montaje FUSE.
  - `export NO_STRIP=1`: Previene fallos de stripping en bibliotecas compartidas complejas empaquetadas por `linuxdeploy`.
- **Recolección multirruta de paquetes**: Debido al aislamiento en `/tmp/cargo-target`, Tauri genera los paquetes en `/tmp/cargo-target/release/bundle/`. El recolector de `dev-forge` escanea recursivamente tanto `/tmp/cargo-target/release/bundle/` como `src-tauri/target/release/bundle/` y copia todos los paquetes `.deb`, `.rpm` y `.AppImage` hacia `/workspace/dist/`.

### 4.8 Saneamiento determinista de versiones semver para WiX Toolset
- Las especificaciones del instalador de Windows (MSI) y de WiX Toolset exigen estrictamente números enteros en formato `Major.Minor.Build` (`Major <= 255`, `Minor <= 255`, `Build <= 65535`). Las etiquetas Semver convencionales (ej. `2.0.1-beta.1` o `1.0.0+build.42`) provocan fallos de sintaxis en `candle.exe`.
- `dev-forge` incorpora un motor de saneamiento de versión:
  - Extrae la versión del manifiesto (`Cargo.toml`, `pyproject.toml`, `package.json`) o del árbol Git (`git describe --tags`).
  - Limpia y formatea los 3 componentes enteros requeridos por WiX (ej. `2.0.1`), asegurando la validez del MSI.
  - Conserva la versión semver completa en los nombres de archivo y en la metadata amigable de Inno Setup (`AppVersion`).

### 4.9 Compilación C por adelantado (AOT) con Nuitka para Python
- Los empaquetadores basados en cargadores ejecutables (como PyInstaller) empaquetan el runtime de Python y el bytecode comprimido, lo que a menudo dispara falsas alarmas heurísticas en motores antivirus y soluciones EDR corporativas en Windows.
- `dev-forge` soporta compilación mediante Nuitka (`--compiler nuitka`):
  - Transpila el código fuente Python a código C nativo y lo compila con GCC (Linux) o MSVC (Windows).
  - Produce ejecutables totalmente autónomos (`--standalone --onefile`) de arranque instantáneo y resistentes a bloqueos heurísticos.

### 4.10 Descubrimiento dinámico de ejecutables de interfaz gráfica y recolección multirruta en Windows
- En proyectos de interfaz de usuario de escritorio basados en Tauri (Tauri v1 y v2), el ejecutable final en Windows adopta el nombre especificado en `productName` de `tauri.conf.json` (por ejemplo, `LexiShield.exe`), el cual difiere comúnmente del nombre del crate en `src-tauri/Cargo.toml` (`lexishield-gui`).
- Para eliminar la fragilidad de nombres prefijados, `dev-forge` implementa un motor de búsqueda dinámica en PowerShell:
  - Inspecciona las rutas candidatas (`C:\target\release`, `src-tauri\target\release`, `target\release`), filtrando ejecutables que no correspondan a dependencias intermedias (`deps`, `build`, `incremental`) ni a la CLI.
  - Genera las copias canónicas (`<app>-gui-windows.x86_64.exe`) y versionadas (`<app>-gui-<version>-windows.x86_64.exe`).
  - Recolecta automáticamente los instaladores y paquetes producidos por Tauri en cualquiera de las tres posibles ubicaciones de bundle hacia `/workspace/dist/`.

### 4.11 Aislamiento de entorno Vagrant y operación fuera del árbol (`VAGRANT_DOTFILE_PATH`)
- Cuando `dev-forge` se ejecuta desde cualquier directorio del sistema host (fuera del repositorio de la forja), Vagrant podría intentar buscar o crear su directorio de estado `.vagrant/` dentro del directorio de trabajo actual del cliente.
- `dev-forge` previene esto forzando en todas sus llamadas:
  - `VAGRANT_CWD`: Apunta permanentemente a la ruta canónica de la forja.
  - `VAGRANT_DOTFILE_PATH`: Apunta estrictamente a `<forge-root>/.vagrant`, asegurando que el estado de las máquinas virtuales sea compartido globalmente y que jamás se contamine el repositorio del usuario.

### 4.12 Preparación efímera de interfaces web en huéspedes Windows (`$env:TEMP\build_ui`)
- Las carpetas compartidas de VirtualBox (`vboxsf` en Windows: `\\VBoxSvr\workspace`) sufren fallos graves de concurrencia, permisos de sockets y enlaces simbólicos cuando empaquetadores basados en Node (como Vite, esbuild o Rollup) ejecutan `npm run build`.
- Para garantizar compilaciones deterministas de aplicaciones web embebidas (ej. interfaces de Tauri), `dev-forge`:
  1. Clona el directorio del frontend (`ui/` o `frontend/`) a almacenamiento volátil nativo del huésped (`$env:TEMP\build_ui`).
  2. Ejecuta `npm run build` en el disco local rápido.
  3. Sincroniza la carpeta compilada resultante (`dist/`) de vuelta al workspace compartido antes de que `cargo` o el compilador anfitrión ensamble el binario final.
- Durante la compilación de GUIs de Tauri en Windows se exporta `$env:DISABLE_WINRES = '1'` para evitar conflictos de símbolos duplicados entre bibliotecas de terceros y `tauri-build`.

### 4.13 Invariante criptográfico anticolisión (CLI frente a GUI por hash SHA-256)
- En proyectos que combinan CLI y GUI en el mismo repositorio (arquitectura multicrate como Tauri v2), una recolección heurística de ejecutables `.exe` puede capturar accidentalmente el binario de la CLI y renombrarlo como GUI, generando ejecutables que abren una consola y terminan de inmediato.
- `dev-forge` aplica un invariante criptográfico estricto:
  1. Calcula el hash SHA-256 del binario de la CLI recién compilado.
  2. Verifica que todo ejecutable cosechado como GUI o incluido en instaladores (WiX MSI / Inno Setup) tenga un nombre diferente y un hash SHA-256 estrictamente distinto a la CLI.
  3. Si no existe un binario GUI genuino, la compilación falla de inmediato con código de salida 1 en lugar de emitir artefactos defectuosos.

### 4.14 Alternativa de compilación cruzada para macOS mediante contenedor `osxcross`
- Para compilar aplicaciones hacia Darwin (`x86_64-apple-darwin` y `aarch64-apple-darwin`) de forma 100% desatendida y sin hardware Apple físico:
  - Si el proyecto no provee su propio Dockerfile, `dev-forge` genera al vuelo un Dockerfile multistage basado en `crazymax/osxcross:latest-ubuntu` y `rust:latest`.
  - Configura los enlaces simbólicos `o64-clang` y `oa64-clang` en el entorno Linux y compila ambos destinos depositando los binarios Mach-O en `dist/`.

### 4.15 Detección y propagación de versiones desde ramas Git
- Cuando un manifiesto cliente define una versión genérica o por defecto (`0.1.0`), `dev-forge` inspecciona la rama Git activa (`git branch --show-current`).
- Si la rama sigue patrones de publicación (`feature/v2.0.1`, `release/2.0.1`, etc.), extrae la versión semver (`2.0.1`) y la sincroniza dinámicamente con los nombres de archivo y con el saneador de 3 dígitos enteros de WiX Toolset para garantizar la integridad del MSI.

---

## 5. Ergonomía del entorno y estabilidad operativa

### 5.1 Cuotas de memoria WinRM en Windows
- Por defecto, WinRM impone un límite estricto de memoria (`MaxMemoryPerShellMB = 512-1024 MB`), lo cual provoca bloqueos de conexión o fallos silenciosos durante compilaciones exigentes de MSVC o C++ nativo.
- El aprovisionamiento de `dev-forge` eleva automáticamente esta cuota a 8192 MB:
  ```powershell
  Set-Item WSMan:\localhost\Shell\MaxMemoryPerShellMB -Value 8192 -Force
  ```

### 5.2 Prevención de latencia en indicadores de terminal (Starship)
- Shells con prompts interactivos (como [Starship](https://starship.rs)) disponen de un módulo `vagrant` que consulta `vagrant status` al ingresar en cualquier directorio que contenga un `Vagrantfile`. Esto introduce una molesta latencia de 1 a 2 segundos por comando.
- Se recomienda desactivar este módulo en la configuración del host (`~/.config/starship.toml`):
  ```toml
  [vagrant]
  disabled = true
  ```

### 5.3 Localización y teclado dinámico de anfitrión a huésped
- Tanto la máquina Linux (`forge-linux`) como la de Windows (`forge-windows`) detectan automáticamente en tiempo de ejecución la distribución de teclado y configuración regional de la máquina anfitriona (host):
  - **Detección en el anfitrión**: En Linux anfitrión inspecciona `localectl`, `/etc/default/keyboard`, `setxkbmap` y `$LANG`. En Windows anfitrión consulta `Get-WinUserLanguageList` y `CultureInfo`.
  - **Mapeo biyectivo**: Normaliza el código de distribución (ej. `es`, `us`, `fr`, `de`, `latam`) y lo traduce al identificador de consola Linux (ej. `es`) y a la etiqueta BCP-47 de Windows (ej. `es-ES`, `en-US`, `fr-FR`).
  - **Aprovisionamiento**: Se inyecta como parámetro en los scripts de aprovisionamiento base (`00-base.sh` en Linux y `00-base.ps1` en Windows), garantizando una experiencia de teclado 100% fiel al host físico del desarrollador sin mapeos manuales.

### 5.4 Entornos de desarrollo remoto con VS Code (`dev-forge ide`)
- Para desarrolladores que prefieren programar directamente dentro del entorno virtualizado (con todas las herramientas y bibliotecas nativas preinstaladas), la CLI ofrece el comando:
  ```bash
  dev-forge ide setup-vscode --project /ruta/a/mi-proyecto --profile rust
  ```
- **Capacidades**:
  - Extrae automáticamente la configuración SSH activa de la máquina virtual (`vagrant ssh-config`).
  - Genera dentro del proyecto la carpeta `.vscode/` con `launch.json`, `tasks.json`, `settings.json` y recomendaciones de extensiones adaptadas al lenguaje (`rust`, `python`, `go`, `java`, `c`).
  - Permite abrir VS Code y conectarse transparentemente a `forge-linux` usando la extensión *Remote - SSH*.

### 5.5 Ergonomía global de la CLI y selección interactiva de proyectos
- **Instalación no intrusiva en `~/.local/bin`**: El comando `dev-forge install-bin` (invocado también de forma transparente durante `dev-forge tune`) genera un enlace simbólico en el directorio estándar de usuario `~/.local/bin/dev-forge`, permitiendo que el comando esté disponible de forma global en cualquier terminal sin requerir elevación de privilegios `root` ni contaminar `/usr/local/bin`.
- **Asistente inteligente de selección de proyectos**:
  - Al ejecutar `dev-forge build` sin indicar explícitamente el flag `--project` / `-p`, el asistente verifica si el directorio de trabajo actual contiene un manifiesto de desarrollo válido (`Cargo.toml`, `pyproject.toml`, `CMakeLists.txt`, `go.mod`, etc.).
  - Si se ejecuta desde un directorio neutro (por ejemplo `~` o `/tmp`), presenta un selector interactivo con los últimos 5 proyectos utilizados (persistidos en `~/.dev-forge/recent_projects.json`) y la posibilidad de ingresar una ruta manual con soporte nativo para expansión de tilde `~`.

### 5.6 Orquestación aislada de ejecutores de CI/CD (`dev-forge runner`)
- Para proyectos que requieren verificación de pipelines de integración continua (como `.gitlab-ci.yml`), DevForge encapsula la ejecución en una máquina virtual dedicada basada en Bento Debian 12 con Docker daemon y `gitlab-runner`.
- **Aislamiento total**: Evita la ejecución de scripts no verificados o contaminantes en el host de desarrollo y elimina la dependencia de runners compartidos en la nube.
- **Modo 100% offline**: Permite instanciar un servidor GitLab Community Edition (CE) local en contenedor, facilitando la validación completa de pipelines antes de realizar publicaciones remotas.
- Para más información técnica y arquitectura detallada, consultar [`docs/gitlab-ci-runner.md`](gitlab-ci-runner.md).

### 5.7 Ergonomía de terminal y mitigación de latencia en Starship Prompt
- La presencia de ficheros `Vagrantfile` en la raíz de los repositorios cliente provoca que prompts modernos como [Starship](https://starship.rs/) intenten consultar la versión de Vagrant (`vagrant --version`), la cual demora entre 1.5s y 2.0s por la carga del runtime de Ruby. Esto supera el timeout predeterminado de Starship (500ms), produciendo advertencias molestas y bloqueos de interfaz en la terminal.
- **Solución arquitectónica de DevForge**: Al centralizar los entornos de compilación fuera del árbol de directorios de los proyectos cliente (`out-of-tree` con `VAGRANT_CWD` y `VAGRANT_DOTFILE_PATH`), los repositorios permanecen 100% limpios de metadatos de Vagrant, garantizando una respuesta instantánea y sin alertas en la consola del desarrollador.

### 5.8 Despliegue instantáneo con imágenes personalizadas (boxes VDI) precompiladas
- Para eliminar la penalización temporal de aprovisionamiento en cada nueva máquina (donde descargar e instalar toolchains puede demorar decenas de minutos), DevForge soporta **boxes VDI personalizadas** precompiladas y selladas.
- **Arquitectura de dos capas**:
  1. **Base box sellada (VDI compacto)**: Aloja todos los toolchains de compilación (Rust, Go, Node, Java, MSVC, WiX), con servicios innecesarios deshabilitados (`bluetooth`, `cups`, `WSearch`, telemetría), bloqueo absoluto de actualizaciones automáticas (`apt-daily`, `wuauserv`) y purga de kernels antiguos manteniendo estrictamente un único kernel activo.
  2. **Playbooks declarativos en Git**: La fuente de la verdad para añadir nuevos lenguajes permanece en `provision/ansible/`. Prototipar un nuevo lenguaje tarda 1-2 minutos con `dev-forge provision`, y cuando se valida, se sella una nueva versión de la box con `dev-forge box package`.
- **Formato VDI nativo**: Al utilizar discos `.vdi` en lugar de `.vmdk`, VirtualBox aprovecha la compactación por bloques vacíos (`modifymedium --compact`), reduciendo el tamaño de transferencia y acelerando la lectura/escritura en disco.
- Para consultar el manual completo, comandos de la CLI y linaje upstream, consultar [`docs/vagrant-boxes-guide.md`](vagrant-boxes-guide.md).
