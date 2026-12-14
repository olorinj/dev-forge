# Firma de Código en Windows (Eliminación de Avisos de SmartScreen)

Cuando un usuario descarga `dev-forge-windows-x86_64.exe`, `dev-forge-cli-windows-x86_64.exe`, `dev-forge-gui-windows-x86_64.exe` o `dev-forge-gui-windows-x86_64.msi` desde GitHub Releases sin firma digital **Authenticode**, Windows Defender SmartScreen muestra la advertencia *"Windows protegió su PC"*.

## Opciones recomendadas (Normativa CA/B Forum post-2023)

Desde junio de 2023, las autoridades certificadoras exigen almacenamiento de claves en HSM FIPS 140-2 Nivel 2+ o KMS en la nube (ya no se emiten archivos `.pfx` descargables).

| Opción | Coste aproximado | Reputación SmartScreen | Integración CI/CD |
| :--- | :--- | :--- | :--- |
| **SignPath.io Foundation** (Open Source) | **Gratis** (requiere licencia OSI y repo público) | Inmediata | GitHub Actions (`signpath/github-action-submit-signing-request`) |
| **Microsoft Trusted Signing** (Azure) | ~**9,99 \$/mes** (plan Basic) | **Inmediata** desde el primer binario | GitHub Actions (`azure/trusted-signing-action@v0.5`) — **ya integrado en `release.yml`** |
| **Certificado EV / OV en HSM** (DigiCert, Sectigo, SSL.com) | ~250–500 \$/año | EV: inmediata · OV: gradual | `signtool.exe` + token USB o Cloud KMS |

## Activación automática en `.github/workflows/release.yml` (Microsoft Trusted Signing)

El workflow `.github/workflows/release.yml` ya incluye los pasos opcionales de firma para `build-cli` y `build-gui` (antes de generar los archivos `.sha256`). Permanecen inactivos si no existen los secretos, por lo que no afectan a las compilaciones sin firmar.

Para activarlos:

1. Crea una cuenta de **Trusted Signing** en Azure Portal, completa la validación de identidad (individual o empresa) y crea un *Certificate Profile* de tipo **Public Trust**.
2. Configura un *Service Principal* (o OIDC) con el rol **Trusted Signing Certificate Profile Signer**.
3. Añade los siguientes secretos en **Settings → Secrets and variables → Actions** del repositorio en GitHub:
   - `AZURE_TENANT_ID`
   - `AZURE_CLIENT_ID`
   - `AZURE_CLIENT_SECRET`
   - `TRUSTED_SIGNING_ENDPOINT` (por ejemplo, `https://eus.codesigning.azure.net/`)
   - `TRUSTED_SIGNING_ACCOUNT` (nombre de tu cuenta de Trusted Signing)
   - `TRUSTED_SIGNING_CERT_PROFILE` (nombre de tu perfil de certificado)

En el siguiente tag `v*`, GitHub Actions firmará automáticamente los `.exe` y el `.msi` con sellado de tiempo RFC 3161 (`http://timestamp.acs.microsoft.com`) antes de calcular los hashes `.sha256` y publicar la release.

## Alternativa gratuita para Open Source: SignPath.io

1. Asegúrate de incluir una licencia OSI estándar en la raíz del repositorio (`LICENSE`, p. ej. MIT o Apache-2.0).
2. Solicita una cuenta gratuita en [SignPath Foundation](https://signpath.org/).
3. Una vez aprobada, sustituye el paso de Trusted Signing por `signpath/github-action-submit-signing-request` apuntando a tu política de firma.

## GitHub Artifact Attestations (Procedencia verificable, sin coste)

> [!NOTE]
> Las **GitHub Artifact Attestations** (`actions/attest-build-provenance@v2`, ya activas en `.github/workflows/release.yml`) prueban criptográficamente mediante Sigstore que los binarios fueron compilados por GitHub Actions desde este repositorio, pero **Windows Defender SmartScreen no las evalúa** (SmartScreen requiere firma Authenticode de una CA de Microsoft).

Cualquier usuario puede verificar la procedencia de un binario descargado con:
```bash
gh attestation verify dev-forge-windows-x86_64.exe --repo olorinj/dev-forge
```

