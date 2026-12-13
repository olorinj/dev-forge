# Guión de Grabación de Demos (`dev-forge` CLI y GUI)

Este documento describe paso a paso cómo grabar los GIFs oficiales del `README.md` (`docs/assets/dev-forge-cli.gif` y `docs/assets/dev-forge-gui.gif`) protegiendo tu privacidad (sin mostrar usuario, nombre de equipo ni rutas personales).

---

## 0. Checklist de Privacidad antes de Grabar

- [ ] Usar siempre el prompt anónimo (`forge$ ` en Linux, `forge> ` en Windows) mediante `clean-shell`.
- [ ] Evitar mostrar rutas con `/home/<usuario>/` o `C:\Users\<usuario>\` en la terminal; usar proyectos de ejemplo con ruta corta o limpia (ej. `/tmp/demo-app`).
- [ ] Redimensionar la ventana de terminal a ~100×28 caracteres y la GUI a ~1024×680 px para que el texto sea legible al escalar a 960 px.
- [ ] Comprobar que `ffmpeg` está instalado (`sudo apt install ffmpeg x11-utils` en Linux / `winget install Gyan.FFmpeg` en Windows).

---

## 1. Demo de Terminal (`docs/assets/dev-forge-cli.gif` — ~22 segundos)

### Preparación

**En Linux:**
```bash
# Terminal 1 (la que se grabará):
./scripts/record-demo.sh clean-shell

# Terminal 2 (controlador de grabación):
./scripts/record-demo.sh cli 24
# -> Haz clic sobre la Terminal 1 cuando lo pida xwininfo
```

**En Windows (PowerShell):**
```powershell
# Terminal 1 (la que se grabará):
.\scripts\record-demo.ps1 -Mode clean-shell

# Terminal 2 (controlador de grabación):
.\scripts\record-demo.ps1 -Mode cli -WindowTitle "dev-forge-demo" -Duration 24
```

### Guión de comandos en la Terminal 1

| Segundo | Comando a ejecutar | Qué demuestra |
| :--- | :--- | :--- |
| `0–5 s` | `dev-forge-cli --help` | Banner ASCII, catálogo completo de subcomandos y CLI ergonómica. |
| `5–11 s` | `dev-forge-cli status` | Estado en tiempo real de las máquinas (`forge-linux`, `forge-windows`, `forge-runner`). |
| `11–17 s` | `dev-forge-cli ide --help` | Integración con VS Code Remote-SSH y perfiles (`full`, `rust`, `python`, `cpp`, `web`, `--no-launch`). |
| `17–24 s` | `dev-forge-cli build --help` | Compilación offline multiplataforma (targets, perfiles y empaquetado nativo). |

---

## 2. Demo de Interfaz Gráfica (`docs/assets/dev-forge-gui.gif` — ~24 segundos)

### Preparación

1. Lanza la GUI compilada:
   ```bash
   cargo run --release -p forge-gui
   ```
2. Inicia el grabador:
   - **Linux**: `./scripts/record-demo.sh gui 24` y haz clic sobre la ventana de `dev-forge`.
   - **Windows**: `.\scripts\record-demo.ps1 -Mode gui -WindowTitle "dev-forge" -Duration 24`.

### Guión de acciones en la GUI

| Segundo | Vista / Acción | Qué demuestra |
| :--- | :--- | :--- |
| `0–5 s` | **Pestaña Compilar**: pasar el cursor por los selectores de objetivo (`all`/`linux`/`windows`) y el dock inferior. | Detección automática de proyecto, barra contextual Tier 2 y dock persistente. |
| `5–14 s` | **Pestaña Máquinas (VMs)**: desplazarse a la tarjeta **IDE Remoto (VS Code Remote-SSH)**, cambiar el perfil de `full` a `rust`, marcar `--no-launch` (mostrando cómo se actualiza el comando CLI equivalente) y desplegar la **Guía detallada de uso**. | Integración completa de `dev-forge-cli ide` con instrucciones rápidas y guía detallada. |
| `14–19 s` | **Pestaña Boxes y almacenamiento**: mostrar las cajas `.box` detectadas y el medidor de espacio en disco. | Gestión visual de boxes pre-compiladas offline. |
| `19–24 s` | **Pestaña Ajustes** o botón de **Tema / Idioma** (`ES`/`EN`) y **Ayuda contextual (`❔`)**. | Cambio instantáneo de tema oscuro/claro, multiidioma y ayuda contextual. |

---

## 3. Verificación Final

Una vez generados ambos archivos:
```bash
ls -lh docs/assets/dev-forge-cli.gif docs/assets/dev-forge-gui.gif
```
Comprueba que cada GIF pesa preferiblemente menos de **2 MB** y que no expone rutas ni nombres de usuario personales antes de hacer `git commit`.

