[English](README.md) | Español

# Dongleless

Usa Lovense Connect en Windows con el Bluetooth de tu propio PC, sin el dongle USB de Lovense.

Dongleless es un proyecto independiente. No está afiliado a Lovense, ni respaldado ni soportado por Lovense. "Lovense" y "Lovense Connect" son nombres de su propietario y se usan aquí solo para decir con qué programa funciona Dongleless.

## Cómo funciona

Lovense Connect para Windows ya puede llegar a los juguetes por el Bluetooth del propio PC, pero lo esconde tras una comprobación de su dongle USB: sin él, muestra "Checking for Lovense USB Bluetooth Adapter" y no avanza. Dongleless desbloquea Connect en su memoria mientras está abierto. Reinicia Connect una vez con un puerto de depuración y luego, cada segundo, elige el modo Bluetooth, le dice a Connect que hay un dongle conectado (`D:107:AABBCCDDEEFF`) y oculta la comprobación del adaptador y el aviso de actualización del dongle. Después, Connect busca los juguetes por Bluetooth como siempre.

No hay controlador, ni puerto serie virtual, ni dongle falso: Dongleless solo habla con Connect a través de ese puerto de depuración.

El modo Bluetooth de Connect tiene dos huecos en Windows, que Dongleless cubre mientras Connect está abierto: el interruptor de la tarjeta de un juguete busca el juguete por Bluetooth, y la tarjeta muestra si el juguete está conectado.

Dongleless nunca cambia los archivos ni los accesos directos de Lovense, y nunca envía comandos a tus juguetes. Connect hace todo eso, como siempre.

## Requisitos

- Windows 10 u 11, de 64 bits (x64). Windows en Arm no está soportado.
- Bluetooth en el PC, encendido.
- [Lovense Connect](https://www.lovense.com/) para Windows, instalado para tu usuario.
- Una cuenta de administrador, una sola vez, para instalar.

## Instalación

1. Descarga `Dongleless-Setup-<versión>.exe` y `SHA256SUMS` desde la página de [Releases](../../releases) y [comprueba la descarga](#comprobar-la-descarga).
2. Abre el instalador. Windows pide permiso de administrador: elige **Sí**.
3. Si Windows muestra una ventana azul **Windows protegió tu PC** (SmartScreen), elige **Más información** y luego **Ejecutar de todas formas**. El instalador no tiene firma de código, así que Windows todavía no conoce a su editor. Hazlo solo con un archivo que descargaste de la página de Releases de este repositorio.
4. Sigue el instalador. Instala Dongleless, que se inicia solo cada vez que inicias sesión en Windows. No instala ningún controlador.
5. Al final, deja marcada la casilla **Ejecutar Dongleless** y elige **Finalizar**.

Ejecuta el instalador otra vez cuando quieras para reparar Dongleless. Ejecutarlo dos veces no cambia nada de lo que ya está en su sitio.

### Actualizar desde 0.2

Dongleless 0.2 instalaba el controlador de puertos serie virtuales com0com y un par de puertos virtuales. Instalar esta versión encima quita ese controlador y el par de puertos, pero solo si los puso el instalador de Dongleless; un com0com que instalaste tú se queda como estaba. Si no se pueden quitar, el instalador te avisa y sigue, y Dongleless funciona igual.

## Uso

1. Desconecta el dongle real de Lovense si tienes uno.
2. Abre Lovense Connect como siempre. Dongleless lo cierra y lo vuelve a abrir una vez, con un puerto de depuración, para poder desbloquearlo. Es normal.
3. Cuando el icono de Dongleless junto al reloj diga **Listo**, elige **Add Toy(s)** en Connect. Connect busca por Bluetooth.

El icono te dice lo que está pasando. Pasa el puntero sobre él, o haz clic, para leer el mensaje:

| El icono dice | Qué hacer |
| --- | --- |
| Listo | En Lovense Connect, elige Add Toy(s). |
| Esperando a Lovense Connect | Abre Lovense Connect y espera unos segundos. |
| Lovense Connect no está instalado | Instala Lovense Connect y ábrelo. |
| Algo salió mal | Cierra Lovense Connect, espera unos segundos y vuelve a abrirlo. |

Para detenerlo, haz clic derecho en el icono y elige **Salir**. Dongleless cierra primero Lovense Connect, así tus juguetes se desconectan, y luego termina. Vuelve a iniciarse la próxima vez que inicies sesión, o desde **Dongleless** en el menú Inicio.

### Lovense Cam Extension

La extensión Lovense Cam Extension del navegador le pregunta a Connect, a través de su API local, si hay un adaptador conectado. Una vez que Dongleless desbloqueó Connect, esa API informa la identidad de dongle de arriba, así que el **Toy Status** de la extensión muestra el juguete conectado. Para comprobarlo, abre Connect bajo Dongleless, conecta tu juguete y luego abre la extensión: Toy Status debería mostrar el juguete.

**Límite conocido:** Dongleless solo completa la identidad del adaptador. Si la extensión comprueba algo más que solo da un dongle real, puede seguir diciendo que no hay adaptador conectado. Esta comprobación se hace a mano, no en las pruebas, así que una actualización de Connect o de la extensión puede cambiar el resultado.

## Idiomas

Dongleless habla inglés, español, portugués de Brasil, ruso, francés, alemán, japonés, italiano, polaco, coreano, chino simplificado y rumano. El inglés y el español están escritos a mano; los demás son traducciones automáticas, y las correcciones son bienvenidas.

- **El icono** sigue los idiomas para mostrar de Windows, en el orden en que Windows los lista: primero el idioma exacto (`pt-BR`), luego el idioma base (`pt`) y luego otra variante del mismo idioma (el portugués de Portugal recibe portugués de Brasil). El chino de China o de Singapur, o cualquier chino simplificado, recibe chino simplificado; las demás variantes de chino se omiten. Si nada coincide, usa inglés. Una frase que falte en una traducción se muestra en inglés.
- **El instalador** usa los mismos idiomas, salvo el rumano, que Inno Setup no traduce de forma oficial: en un Windows en rumano funciona en inglés. Si ninguno de sus idiomas coincide con el idioma para mostrar de Windows, pregunta cuál usar. Cuando lo ejecutas otra vez, conserva el idioma que elegiste la primera vez.

Si algo falla, el registro está en `%LOCALAPPDATA%\Dongleless\dongleless.log`. Adjúntalo cuando informes de un problema.

## Comandos

Dongleless se instala en `C:\Program Files\Dongleless`. Además de iniciar el icono, `Dongleless.exe` acepta estos comandos. Es un programa con ventanas, así que desde PowerShell ejecútalo con `Start-Process -Wait` para ver su código de salida:

```powershell
(Start-Process "$env:ProgramFiles\Dongleless\Dongleless.exe" -ArgumentList "inspect-connect" -Wait -PassThru).ExitCode
```

| Comando | Qué hace |
| --- | --- |
| `inspect-connect` | Escribe `%LOCALAPPDATA%\Dongleless\connect-inspection.json`, que describe cómo está construido Lovense Connect y por dónde llega al dongle. Solo lee: nunca cambia, reinicia ni cierra Connect. Ejecútalo mientras Connect funciona bajo Dongleless y adjunta el archivo cuando informes de que Connect cambió. |

## Comprobar la descarga

Cada release incluye `SHA256SUMS`, las sumas SHA-256 del instalador y de `dongleless-<versión>.spdx.json`, la lista de materiales de software (SBOM) SPDX del código fuente y sus crates de Rust fijados. Comprueba siempre el instalador con ese archivo antes de ejecutarlo. En PowerShell, en la carpeta donde guardaste los dos archivos:

```powershell
(Get-FileHash .\Dongleless-Setup-<versión>.exe -Algorithm SHA256).Hash
Get-Content .\SHA256SUMS
```

Los dos hashes deben ser iguales (no importan las mayúsculas). En Linux o macOS, `sha256sum -c SHA256SUMS --ignore-missing` lo comprueba por ti.

Las releases compiladas mientras este repositorio es público tienen además una atestación de procedencia de compilación, que demuestra que el instalador lo compiló el flujo de trabajo de este repositorio. GitHub ofrece atestaciones a repositorios privados solo en Enterprise Cloud, así que las releases compiladas mientras el repositorio era privado no tienen ninguna; para ellas, `SHA256SUMS` es la única comprobación. Cuando una release tiene atestación, compruébala con la [CLI de GitHub](https://cli.github.com/):

```
gh attestation verify Dongleless-Setup-<versión>.exe --repo aeternus-oss/dongleless
```

## Desinstalación

Abre **Configuración > Aplicaciones > Aplicaciones instaladas**, busca **Dongleless** y elige **Desinstalar**.

Esto detiene Dongleless y quita el programa y su entrada de inicio de sesión. Lovense Connect no se toca.

## Riesgos

**Lovense Connect funciona con un puerto de depuración mientras Dongleless está activo.** Para pasar Connect a Bluetooth, Dongleless lo reinicia con un puerto de depuración remota, que permite a los programas del mismo PC controlar Connect. El puerto escucha solo en tu propio PC (127.0.0.1), nunca en la red, y su número cambia cada vez. Cualquier programa que ya se esté ejecutando en tu PC podría usarlo mientras Connect está abierto. Dongleless solo lo usa para desbloquear Connect: elegir Bluetooth, informar la identidad de dongle, reparar las tarjetas de los juguetes y ocultar los avisos del dongle. Si eso no es aceptable en tu PC, no uses Dongleless.

**Puede dejar de funcionar tras una actualización de Lovense Connect.** Dongleless depende de cómo funciona Connect por dentro hoy. Busca las piezas que necesita en lugar de fiarse de un número de versión, y si faltan el icono dice que algo salió mal, pero una actualización puede romperlo igualmente.

## Code signing policy

Roles: el mantenedor de este repositorio es el autor, el revisor y el aprobador de cada cambio. Cada cambio llega a `main` mediante una pull request que pasa las comprobaciones `zizmor`, `build` y `secrets`, y nadie puede hacer force-push a `main` ni borrarla. Las releases las compila solo `.github/workflows/build.yml` a partir de una etiqueta `v*`, nunca en un ordenador personal.

Las releases de Dongleless no llevan ninguna firma de código hoy. Comprueba cada descarga como se describe en [Comprobar la descarga](#comprobar-la-descarga).

Privacidad: Dongleless no recopila ningún dato; solo se comunica con Lovense Connect en 127.0.0.1. No tiene telemetría ni abre ninguna otra conexión.

Para informar de una vulnerabilidad, consulta [SECURITY.md](SECURITY.md).

## Licencia

Dongleless se publica bajo la [Licencia MIT](LICENSE). Consulta [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) para los componentes incluidos, con enlaces a su código fuente.

## Para desarrolladores

Dongleless es un único programa en Rust, `Dongleless.exe`, con su código en `src/`. `cargo build --release --target x86_64-pc-windows-msvc` lo compila; sin comando inicia el programa del icono, `inspect-connect` escribe el informe de inspección descrito en [Comandos](#comandos) y `--version` muestra su versión. El script del instalador es `installer/dongleless.iss`; `.github/workflows/build.yml` compila el programa y el instalador en un runner de Windows con Cargo e Inno Setup, en las pull requests (como artefacto) y en las etiquetas `v*` (como recurso de la release). La compilación falla si `Dongleless.exe` pesa más de 6 MiB.

Las pruebas usan simulaciones, así que también se ejecutan en Linux; las pruebas que ejecutan el desbloqueo en una página simulada de Connect necesitan además `node`, y pasan sin ejecutarlo si `node` no está instalado. Antes de una pull request, ejecuta:

```
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo fmt --check
cargo audit
```

Las tareas de compilación están en el crate `xtask`: `cargo run -p xtask -- messages` y `cargo run -p xtask -- size-gate <archivo>`. `THIRD_PARTY_NOTICES.md` lo genera [cargo-about](https://github.com/EmbarkStudios/cargo-about) a partir de `about.toml` y `about.hbs`; después de cambiar una dependencia, regéneralo y confírmalo, porque la compilación falla mientras esté desactualizado:

```
cargo about generate --locked about.hbs -o THIRD_PARTY_NOTICES.md
```

### Traducciones

Cada idioma tiene una carpeta en `locales/` con el nombre de su etiqueta (`en`, `pt-BR`, `zh-Hans`, ...) y dos archivos [Fluent](https://projectfluent.org/): `tray.ftl` para el icono e `installer.ftl` para los mensajes propios del instalador. El inglés es la referencia: cada archivo tiene las mismas claves y los mismos marcadores (`{ $code }`, `{ $log }`) que `en`, los textos del icono caben en 127 caracteres, y en `installer.ftl` `\n` empieza una línea nueva. Los archivos traducidos automáticamente empiezan con `# Machine-translated. Corrections welcome.` Las pruebas comprueban todo esto.

El programa incluye los archivos `tray.ftl` al compilarse. El instalador no lee los archivos `.ftl` por sí mismo: la tarea `messages` los escribe en `installer/messages.iss`, que `installer/dongleless.iss` incluye. Después de cambiar un `installer.ftl`, regenéralo y confirma los dos; las pruebas fallan mientras esté desactualizado:

```
cargo run -p xtask -- messages
```

En el instalador solo entran los idiomas con traducción oficial de Inno Setup 7, listados en `OFFICIAL_INNO_LANGUAGES` en `xtask/src/messages.rs`.
