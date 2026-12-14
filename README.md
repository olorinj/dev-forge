# dev-forge

> **Forja universal de compilación y desarrollo multiplataforma (100% offline)**

`dev-forge` es un orquestador autónomo diseñado para compilar y empaquetar aplicaciones en múltiples lenguajes (**Rust, Java, Python, Go, Node.js y C/C++**) hacia múltiples plataformas (**Linux, Windows nativo con MSVC y macOS**) mediante entornos virtualizados limpios y aislados, sin requerir conexión a internet obligatoria ni contaminar el sistema operativo anfitrión.

---

## De la chispa al fuego: el día en que la forja cobró vida propia

En un mundo de desarrollo cada vez más hiperconectado, donde casi cualquier compilación depende de cadenas de suministro remotas y servidores en la nube que devoran telemetría —y en algunos casos también costes—, siempre he defendido el valor del software artesanal: la soberanía de compilar en local, cara a cara con el silicio.

Todo desarrollador conoce esa sensación: estás inmerso en un proyecto apasionante (en mi caso, forjando el escudo de privacidad de [LexiShield](https://github.com/olorinj/lexishield)) y de pronto te encuentras en un laberinto de entornos. Necesitas que tu criatura hable con soltura en Linux, vista con elegancia nativa en Windows y respire en macOS.

Al principio, **dev-forge** era solo un humilde aprendiz en el rincón más oscuro del taller: unos cuantos scripts de apoyo para no tener que saturar mi máquina anfitriona con gigas de SDKs incompatibles ni alterar mi sistema operativo personal o corporativo. Pero los proyectos, al igual que los personajes en una buena historia, tienen la costumbre de crecer, evolucionar y reclamar su propio destino.

La chispa prendió en el fuelle. El aprendiz superó con creces su propósito original, cobró identidad propia y se convirtió en la auténtica piedra angular de todos mis desarrollos: una cámara de forja hermética, 100% aislada y offline. Un lugar donde cualquier código fuente entra como mineral en bruto y emerge templado como un binario nativo de alta precisión, sin que un solo byte ensucie el sistema anfitrión.

Hoy sale del taller personal para abrirse al mundo. Si os aporta la misma libertad, limpieza y control que a mí, la forja habrá cumplido su propósito.

> [!NOTE]
> **Aviso sobre la licencia de Windows**:  
> **Aviso legal sobre `forge-windows` (Evaluación de Microsoft):**
> La box `dev-forge-windows` deriva de la imagen comunitaria [`gusztavvargadr/windows-server-2022-standard-core`](https://app.vagrantup.com/gusztavvargadr/boxes/windows-server-2022-standard-core), basada en *Microsoft Windows Server 2022 Standard Core Evaluation* (periodo de evaluación de 180 días). Se ofrece **exclusivamente para desarrollo local, pruebas y verificación de compilaciones MSVC**, sin incluir ni otorgar licencia comercial de Microsoft. Microsoft, Windows y Windows Server son marcas registradas de Microsoft Corporation. El usuario es el único responsable de cumplir los términos de licencia de Microsoft y de aplicar su propia licencia válida o reconstruir la imagen localmente mediante `dev-forge box rebuild forge-windows`.

### Reconocimientos y linaje
Un agradecimiento muy especial a los proyectos de la comunidad sobre cuya base se sustenta esta forja:
* Al equipo del [Bento Project (Chef Software)](https://app.vagrantup.com/bento/boxes/debian-12) por su sólida base de **Debian 12**.
* A [Gusztáv Varga (`gusztavvargadr`)](https://app.vagrantup.com/gusztavvargadr/boxes/windows-server-2022-standard-core) por su trabajo automatizando imágenes de **Windows Server Core**.

Gracias a su trabajo ha sido posible consolidar las custom boxes de DevForge en formato VDI.

---

## Flujo de trabajo y arquitectura multibinario

```mermaid
flowchart TD
    User(["👤 Usuario invoca dev-forge"]) --> Shim["⚡ Lanzador shim: dev-forge"]
    Shim -->|Subcomando o --cli| CLI["🖥 dev-forge-cli<br/>(CLI puro sin dependencias GUI)"]
    Shim -->|Sin argumentos + pantalla / --gui| GUI["🎨 dev-forge-gui<br/>(Interfaz nativa Rust egui/eframe)"]
    GUI -->|Ejecución asíncrona| CLI
    CLI --> LinuxVM["🐧 forge-linux<br/>(Linux / macOS)"]
    CLI --> WinVM["🪟 forge-windows<br/>(MSVC / WiX / Tauri)"]
    CLI --> RunnerVM["🤖 forge-runner<br/>(Docker / GitLab Runner)"]
    LinuxVM --> Dist["📦 dist/<br/>(Binarios e instaladores)"]
    WinVM --> Dist
```

### Interfaz gráfica de escritorio (`dev-forge-gui`)
`dev-forge` (v**3.0.1**) incorpora una interfaz gráfica nativa ultraligera construida en Rust con `egui` / `eframe` (sin requerir WebKit ni Node.js):
- **Barras contextuales adaptativas (Tier 1 y Tier 2)**: acceso en 1 clic a proyecto activo, destino, componente, empaquetado y control de VMs/boxes, con modo lienzo limpio (`F11`) y ayuda contextual (`❔` / `F1`).
- **IDE Remoto (VS Code Remote-SSH) integrado**: tarjeta dedicada en la vista **Máquinas (VMs)** con selector de máquina, perfil (`full`, `rust`, `python`, `cpp`, `web`), opción `--no-launch`, vista previa del comando CLI equivalente, instrucciones rápidas y guía detallada desplegable.
- **Multiidioma automático (i18n) sincronizado CLI + GUI**: detecta el idioma del sistema operativo y ofrece soporte nativo en **español (`es`)**, **inglés (`en`)**, **chino simplificado (`zh`)**, **alemán (`de`)** y **francés (`fr`)**, persistiendo preferencias en `~/.dev-forge/config.toml` y propagando `DEV_FORGE_LANG` a `dev-forge-cli`.
- **Tema oscuro y claro de alto contraste** (contrato visual en [`DESIGN.md`](DESIGN.md)) e icono minimalista de forja integrado en la barra superior, ayuda contextual y ejecutables `.exe` de Windows.
- **Dock inferior persistente**: estado en tiempo real, botón directo de compilación (`F5`) / cancelación y consola integrada redimensionable y maximizable (buffer FIFO de 2.000 líneas en memoria + log completo en `~/.dev-forge/logs/` con botón **Abrir log**).

### Vista previa en acción (GUI y Terminal)

| Interfaz gráfica (`dev-forge-gui`) | Terminal (`dev-forge-cli`) |
| :---: | :---: |
| ![Demo de dev-forge-gui](docs/assets/dev-forge-gui.gif) | ![Demo de dev-forge-cli](docs/assets/dev-forge-cli.gif) |

> Para regenerar estas capturas animadas con prompt anónimo y sin exponer rutas personales, consulta el [Guión de grabación de demos](docs/DEMO_SCRIPT.md) y los scripts [`scripts/record-demo.sh`](scripts/record-demo.sh) (Linux) / [`scripts/record-demo.ps1`](scripts/record-demo.ps1) (Windows).

---

## Características principales

- **100% offline**: Ejecución y empaquetado directo en local sin depender de servicios remotos de CI ni transferir código a la nube.
- **Soporte multilenguaje nativo**:
  - **Rust**: Soporte completo para aplicaciones CLI, GUIs nativas en **`egui` / `eframe`** (crate único y workspaces multibinario con `.deb`/`.rpm`/`.AppImage`/`.msi`) y GUIs en **Tauri**.
  - **Java**: OpenJDK 21 LTS y Gradle.
  - **Python**: Empaquetado en ejecutables independientes con PyInstaller y gestión con UV o Poetry.
  - **Go**: Binarios estáticos de alto rendimiento.
  - **C / C++**: GCC, Clang, CMake y MSVC nativo con enlazado criptográfico del sistema.
  - **Node.js**: Entorno LTS y empaquetadores web modernos.
- **Entornos aislados e inmutables**:
  - `forge-linux`: Debian 12 optimizado con enlazador ultrarrápido `mold` y Docker para compilación cruzada hacia macOS.
  - `forge-windows`: Windows Server 2022 Standard Core con Visual Studio 2022 Build Tools (MSVC nativo) y generadores de instaladores (WiX / InnoSetup).
  - `forge-runner`: Debian 12 dedicado con Docker daemon y GitLab Runner para pruebas de integración continua aisladas y 100% offline.
- **Aislamiento en el proyecto cliente**: El proyecto cliente no necesita scripts complejos de virtualización; `dev-forge` monta temporalmente la carpeta y deposita los resultados en `dist/`.
- **Integración con directrices de agentes**: Conexión simbólica directa a `.agents` para heredar las directrices y estándares del ecosistema central.

---

## Instalación y requisitos en el anfitrión

`dev-forge` está diseñado para ejecutarse como orquestador anfitrión en **Linux**, **Windows** y **macOS**:

### Requisitos por sistema operativo anfitrión

| Sistema anfitrión | Hipervisor y herramientas | Shell compatible | Instalación recomendada |
| :--- | :--- | :--- | :--- |
| **Linux** (Debian, Ubuntu, Fedora, Arch) | VirtualBox (>= 7.0), Vagrant (>= 2.3) | **Bash** (>= 4.0) | `sudo apt install virtualbox vagrant` |
| **Windows** (10 / 11) | VirtualBox (>= 7.0), Vagrant (>= 2.3) | **PowerShell** (5.1 o 7+) | `winget install Oracle.VirtualBox HashiCorp.Vagrant` o `choco install virtualbox vagrant` |
| **macOS** (Intel / Apple Silicon) | VirtualBox (>= 7.0), Vagrant (>= 2.3) | **Zsh** o **Bash** | `brew install --cask virtualbox vagrant` |

> [!NOTE]
> En **macOS con Apple Silicon (M1/M2/M3/M4)**, VirtualBox 7.x ejecuta máquinas virtuales compatibles con arquitecturas ARM. Para compilar ejecutables x86_64 o Windows MSVC, la forja se apoya en emulación y en el compilador cruzado `forge-linux`.

---

### Preparación de la CLI

#### Instalación universal en una línea (recomendada)

##### En Linux y macOS (Bash / Zsh):
```bash
curl -fsSL https://raw.githubusercontent.com/olorinj/dev-forge/main/install.sh | bash
```
> El instalador detecta la arquitectura de tu procesador (Intel/AMD x86_64 o Apple Silicon aarch64), instala el binario en `~/.local/bin`, configura automáticamente el `$PATH` en tu archivo de inicio (`~/.bashrc` o `~/.zshrc`), ejecuta `dev-forge tune` para dimensionar las VMs a tu hardware y realiza el diagnóstico pre-vuelo con `dev-forge doctor`.

##### En Windows (PowerShell 5.1 / 7+):
```powershell
irm https://raw.githubusercontent.com/olorinj/dev-forge/main/install.ps1 | iex
```
> El script descarga o compila `dev-forge.exe`, lo instala en `%LOCALAPPDATA%\Programs\dev-forge\bin`, genera el wrapper `dev-forge.cmd`, actualiza de forma permanente el `PATH` del usuario en el Registro de Windows (sin requerir permisos de administrador) y ejecuta el dimensionamiento automático.

---

#### Instalación desde repositorio clonado
Si has clonado el repositorio localmente, puedes ejecutar el instalador directo:
```bash
# En Linux / macOS:
./install.sh

# En Windows (PowerShell):
.\install.ps1
```

O utilizar el auto-dimensionamiento del anfitrión mediante `install-bin`:
```bash
# Auto-detecta recursos e instala el ejecutable dev-forge
dev-forge tune

# O alternativamente:
dev-forge install-bin
```

#### En Linux y macOS (Bash / Zsh)
Añade la carpeta `bin/` al `PATH` o define un alias:
```bash
# Añadir al PATH permanentemente
export PATH="/home/usuario/DEV/dev-forge/bin:$PATH"

# O mediante alias rápido
alias dev-forge="/home/usuario/DEV/dev-forge/bin/dev-forge"
```

#### En Windows (PowerShell / CMD)
Una vez ejecutado `install.ps1` o `dev-forge install-bin`, `dev-forge` queda disponible en el PATH del usuario y en su perfil de PowerShell. Si trabajas directamente sobre el repositorio clonado, puedes añadir la carpeta `bin` a tu PATH o crear un alias:
```powershell
# Añadir al PATH de la sesión o del usuario
$env:Path += ";C:\DEV\dev-forge\bin"

# O crear un alias en tu $PROFILE
Set-Alias -Name dev-forge -Value "C:\DEV\dev-forge\bin\dev-forge.cmd"
```

#### Ejecución directa con Python 3
Alternativamente, `dev-forge` puede ejecutarse directamente mediante su motor en Python sin requerir compilación previa:
```bash
# Lanzador directo
python3 dev-forge.py --help

# O como módulo instalado
python3 -m dev_forge tune
```

---

## Uso rápido de la CLI

El orquestador ofrece paridad total de comandos en ambos shells:

### 1. Compilar cualquier proyecto

#### Menú interactivo guiado (por defecto)
Si ejecutas `dev-forge build` sin parámetros, el orquestador inicia un asistente interactivo en terminal para guiarte en 5 pasos:
1. **Selección de proyecto**: Si te encuentras en un proyecto, lo selecciona automáticamente; si estás en un directorio neutro, te permite elegir entre los últimos 5 proyectos usados o introducir una ruta manual (con soporte para `~`).
2. **Componente**: Todos (CLI + GUI), solo CLI, solo aplicación GUI o ejecutables de prueba (`test runners`).
3. **Destino (Target OS)**: Todos (Linux, Windows, macOS), solo Linux, solo Windows o solo macOS.
4. **Formato de salida**: Binarios directos + paquetes/instaladores (AppImage, deb, rpm, MSI, Inno Setup), solo binarios directos, solo paquetes, o **binario único puro** (1 solo ejecutable con versión explícita y aceleración `--no-bundle`).
5. **Modo**: Release (optimizado) o Testing / Debug.

```bash
# Lanzar asistente interactivo
dev-forge build
```

#### Modo no interactivo (parámetros directos)
```bash
# Compilar proyecto en Rust o Tauri hacia todos los destinos
dev-forge build -p /ruta/a/mi-proyecto -t all

# Compilar solo la aplicación GUI de escritorio hacia Windows
dev-forge build -p /ruta/a/mi-proyecto -t windows --component gui

# Compilar solo el ejecutable GUI de Linux (1 único fichero, sin AppImage ni .deb)
dev-forge build -p /ruta/a/mi-proyecto -t linux --component gui --package single

# Compilar solo ejecutables para pruebas / test suite en Linux
dev-forge build -p /ruta/a/mi-proyecto -t linux --test

# Compilar proyecto Rust + egui/eframe (GUI Linux/Windows con paquetes nativos opcionales)
dev-forge build -p /ruta/a/mi-app-egui -t all --component gui

# Compilar proyecto en Java (JAR)
dev-forge build -p /ruta/a/mi-app-java -t linux

# Compilar script Python en ejecutable Windows con Nuitka (C nativo)
dev-forge build -p /ruta/a/mi-script -t windows --compiler nuitka
```

### 2. Gestión de máquinas virtuales

El comando `dev-forge` unifica el control de las máquinas en Linux, macOS y Windows:

```bash
dev-forge status                               # Consultar estado de las VMs
dev-forge up forge-linux                       # Iniciar VM (pregunta si descargar box de GitHub o crear localmente)
dev-forge up forge-linux --box-source github   # Descargar box precompilada sin preguntar (o --box-source build)
dev-forge halt                                 # Detener todas las VMs para liberar RAM
dev-forge destroy forge-linux                  # Eliminar una VM de VirtualBox y Vagrant (admite -y)
dev-forge ssh                                  # Abrir terminal interactiva en forge-linux
dev-forge box list                             # Listar boxes instaladas en Vagrant
dev-forge box remove olorinj/dev-forge-linux   # Eliminar una box instalada en Vagrant
dev-forge box publish linux --version 1.0.0    # Publicar box en GitHub Releases (limpia .part* automáticamente; --keep-parts para conservarlas)
```

### 3. Validación de salud y pruebas del entorno (`test-vm`)

Para verificar que las toolchains, variables del kernel y enlazadores estén 100% operativos dentro de cada máquina virtual:

```bash
dev-forge test-vm forge-linux   # Verifica servicios, kernel sysctl, tmpfs y ccache en Debian 12
dev-forge test-vm forge-windows # Verifica toolchains (MSVC, Rust, Python, Go, Node, Java, CMake, Ninja)
```

### 4. Diagnóstico previo (`doctor`) y mantenimiento de almacenamiento

Audita automáticamente la virtualización por hardware (VT-x/AMD-V), memoria RAM, espacio en disco, estado de VirtualBox/Vagrant, puertos y controladores del anfitrión:

```bash
dev-forge doctor                     # Auditoría integral previa del host y las VMs
dev-forge clean-cache                # Limpiar toda la caché persistente (~/.dev-forge/cache)
dev-forge clean-cache -s cargo       # Limpiar solo la caché de un subsistema (cargo, go, pip, gradle, sccache)
dev-forge compact                    # Compactar y reducir discos virtuales de todas las VMs (recupera espacio en host)
dev-forge compact linux              # Compactar solo forge-linux (limpieza interna + zeroing + compactación)
```

### 5. Configuración de entornos de desarrollo en VS Code (`ide`)

`dev-forge` permite convertir la máquina virtual `forge-linux` (u otra VM de la forja) en un entorno de desarrollo interactivo para VS Code conectado vía Remote-SSH, registrando automáticamente `~/.ssh/config` e inyectando `.vscode/extensions.json` y `.vscode/settings.json`:

```bash
# Abrir VS Code Remote con perfil completo (por defecto)
dev-forge ide forge-linux --profile full --project /ruta/a/mi-proyecto

# Configurar entorno para Rust (rust-analyzer, CodeLLDB, rustfmt)
dev-forge ide forge-linux --profile rust --project /ruta/a/mi-proyecto

# Configurar entorno para Python (Pylance, Ruff)
dev-forge ide forge-linux --profile python --project /ruta/a/mi-proyecto

# Solo registrar ~/.ssh/config y perfil .vscode sin lanzar la ventana de VS Code
dev-forge ide forge-linux --profile cpp --project /ruta/a/mi-proyecto --no-launch
```

Perfiles disponibles: `full`, `rust`, `python`, `cpp` y `web`. También disponible directamente desde la tarjeta **IDE Remoto (VS Code Remote-SSH)** en la pestaña **Máquinas (VMs)** de `dev-forge-gui`.

### 6. Orquestación aislada de CI/CD runners (`runner`)

Para validar pipelines de integración continua (`.gitlab-ci.yml`) sin contaminar el host ni depender de minutos en la nube, `dev-forge` ofrece un entorno runner aislado con Docker y GitLab Runner:

```bash
# Iniciar la máquina virtual del runner
dev-forge runner up

# Registrar el runner contra un repositorio remoto
dev-forge runner register <TOKEN> [https://gitlab.com]

# Levantar servidor GitLab CE local para pruebas 100% offline (puerto 8080)
dev-forge runner start-gitlab

# Consultar estado, sesión SSH o detener
dev-forge runner status
dev-forge runner ssh
dev-forge runner halt
```

Para más detalles sobre la arquitectura del runner aislado, consulta [`docs/gitlab-ci-runner.md`](docs/gitlab-ci-runner.md).

---

## Banco de pruebas multilenguaje (`HashForge`)

`dev-forge` incluye un banco de pruebas integral en [`examples/hashforge/`](examples/hashforge/README.md) compuesto por **7 implementaciones** que calculan exactamente los mismos resúmenes criptográficos (**SHA-256** y **MD5**) sobre un vector de prueba constante (`"dev-forge test"`):

- **SHA-256 esperado**: `3424cecd9bc9384046f4b97b5012cc51037a0a58cbf547642dc71dc6a0ac0825`
- **MD5 esperado**: `253c885072f588436970bcbc0fe47b9e`

### Matriz de lenguajes soportados en el test

| Lenguaje | Directorio | Sistema de construcción | Salida Linux | Salida Windows (Binario + Setup + MSI) |
| :--- | :--- | :--- | :--- | :--- |
| **Rust** | [`rust/`](examples/hashforge/rust/) | Cargo | `dist/hashforge` (ELF 64-bit) | `dist/hashforge.exe` + `-setup.exe` + `.msi` |
| **Python** | [`python/`](examples/hashforge/python/) | PyInstaller / UV | `dist/hashforge-py` | `dist/hashforge-py.exe` + `-setup.exe` + `.msi` |
| **C (C99)** | [`c/`](examples/hashforge/c/) | CMake / OpenSSL / CryptoAPI | `dist/hashforge-c` | `dist/hashforge-c.exe` + `-setup.exe` + `.msi` |
| **C++ (C++17)** | [`cpp/`](examples/hashforge/cpp/) | CMake / Ninja / MSVC | `dist/hashforge-cpp` | `dist/hashforge-cpp.exe` + `-setup.exe` + `.msi` |
| **Go** | [`go/`](examples/hashforge/go/) | Go toolchain | `dist/hashforge-go` | `dist/hashforge-go.exe` + `-setup.exe` + `.msi` |
| **Java** | [`java/`](examples/hashforge/java/) | Gradle (Java 21 LTS) | `dist/hashforge-java.jar` | `dist/hashforge-java.jar` |
| **Node.js** | [`node/`](examples/hashforge/node/) | Node.js / Web Crypto | `dist/hashforge-node.js` | `dist/hashforge-node.js` |

> [!TIP]
> **Empaquetado e iconos automáticos en Windows**: En cada compilación para Windows, `dev-forge` detecta automáticamente si el proyecto tiene un icono (`.ico` o `.png`, con conversión automática a ICO multi-resolución) y genera simultáneamente en `dist/` el ejecutable autónomo (`.exe`), el instalador ejecutable Inno Setup (`<app>-setup.exe`) y el paquete corporativo Windows Installer (`<app>.msi`), vinculando el icono a accesos directos y al desinstalador de Windows.

### Ejecución de pruebas para todos los lenguajes

#### En Linux / macOS (Bash)
```bash
# Ejecutar TODOS los lenguajes en AMBAS máquinas virtuales (Linux y Windows):
bash examples/hashforge/test.sh all all

# Ejecutar TODOS los lenguajes SOLO en Linux:
bash examples/hashforge/test.sh all linux

# Ejecutar TODOS los lenguajes SOLO en Windows:
bash examples/hashforge/test.sh all windows

# Probar un lenguaje específico (ej. rust, python, go, java, c, cpp, node):
bash examples/hashforge/test.sh rust linux
bash examples/hashforge/test.sh rust windows
bash examples/hashforge/test.sh python windows
```

#### En Windows (PowerShell)
```powershell
# Ejecutar TODOS los lenguajes en AMBAS máquinas virtuales:
.\examples\hashforge\test.ps1 -Language all -Target all

# Ejecutar TODOS los lenguajes SOLO en Windows:
.\examples\hashforge\test.ps1 -Language all -Target windows

# Probar un lenguaje específico:
.\examples\hashforge\test.ps1 -Language rust -Target windows
.\examples\hashforge\test.ps1 -Language python -Target windows
.\examples\hashforge\test.ps1 -Language java -Target windows
```

> [!NOTE]
> Para más detalles sobre cada lenguaje y compilación individual, consulta la [Guía completa de HashForge](examples/hashforge/README.md).

---

## Documentación técnica detallada

Para consultar detalles de implementación, diagramas de arquitectura interna o guías específicas, revisa los documentos dedicados:

- [Arquitectura del sistema y flujo de datos](docs/architecture.md)
- [Guía y procedimiento de custom boxes (empaquetado y actualización)](docs/vagrant-boxes-guide.md)
- [Arquitectura de subagentes especializados y flujo de delegación](docs/subagents.md)
- [Compilación y firmado de interfaces gráficas para macOS desde Linux](docs/macos-gui-compilation.md)
- [Referencia de lenguajes y ecosistemas soportados](docs/supported-languages.md)
- [Guión de grabación de demos (CLI y GUI)](docs/DEMO_SCRIPT.md)
- [Firma de código en Windows (SmartScreen)](docs/WINDOWS_SIGNING.md)
- [Registro de cambios (Changelog)](CHANGELOG.md)

---

## Licencia

Este proyecto está licenciado bajo los estándares internos del ecosistema de desarrollo de software.

