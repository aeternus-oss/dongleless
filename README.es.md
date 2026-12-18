[English](README.md) | Español

# Dongleless

Usa Lovense Connect en Windows con el Bluetooth de tu propio PC, sin el dongle USB de Lovense.

Estas instrucciones describen la versión 0.6.0. Consulta la [política de privacidad](PRIVACY_POLICY.md).

Dongleless es un proyecto independiente. No está afiliado a Lovense, ni respaldado ni soportado por Lovense. "Lovense" y "Lovense Connect" son nombres de su propietario y se usan aquí solo para decir con qué programa funciona Dongleless.

## Cómo funciona

Lovense Connect para Windows ya puede llegar a los juguetes por el Bluetooth del propio PC, pero lo esconde tras una comprobación de su dongle USB: sin él, muestra "Checking for Lovense USB Bluetooth Adapter" y no avanza. Dongleless desbloquea Connect en su memoria mientras está abierto. Reinicia Connect una vez con un puerto de depuración y luego sigue haciendo tres cosas: elige el modo Bluetooth, le dice a Connect que hay un dongle conectado (`D:107:AABBCCDDEEFF`) y oculta la comprobación del adaptador y el aviso de actualización del dongle. Después, Connect busca los juguetes por Bluetooth como siempre. Dongleless revisa Connect cada segundo hasta que el icono diga **Listo**, y después cada 5 segundos, y se ejecuta en el modo de eficiencia de Windows, así que usa muy poco de tu PC.

No hay controlador, ni puerto serie virtual, ni dongle falso: Dongleless solo habla con Connect a través de ese puerto de depuración.

El modo Bluetooth de Connect tiene dos huecos en Windows, que Dongleless cubre mientras Connect está abierto: el interruptor de la tarjeta de un juguete busca el juguete por Bluetooth, y la tarjeta muestra si el juguete está conectado.

Dongleless nunca cambia los archivos ni los accesos directos de Lovense, y nunca envía comandos a tus juguetes. Connect hace todo eso, como siempre.

## Requisitos

- Windows 10 u 11, de 64 bits (x64). Windows en Arm no está soportado.
- Bluetooth en el PC, encendido.
- [Lovense Connect](https://www.lovense.com/) para Windows, instalado para tu usuario.

## Instalación

1. Descarga `Dongleless-Setup-<versión>.exe` desde la página de [Releases](../../releases).
2. Ejecútalo y elige su idioma. Instala Dongleless solo para tu usuario, de forma predeterminada en `%LOCALAPPDATA%\Programs\Dongleless`, así que Windows no pide permiso de administrador. Puedes elegir otra carpeta.
3. Si Windows muestra una ventana azul **Windows protegió tu PC** (SmartScreen), elige **Más información** y luego **Ejecutar de todas formas**. El instalador no tiene firma de código, así que Windows todavía no conoce a su editor. Hazlo solo con un archivo que descargaste de la página de Releases de este repositorio. Si quieres estar más seguro, puedes [comprobar la descarga](#avanzado-comprobar-la-descarga-opcional).
4. El instalador ofrece un acceso directo en el escritorio e iniciar Dongleless cada vez que inicias sesión en Windows; las dos opciones vienen marcadas. Añade **Dongleless** al menú Inicio y no instala ningún controlador.
5. En la última página, deja marcada la opción de abrir Dongleless. Una ventana de bienvenida te dice que Dongleless funciona junto al reloj, que en Windows 11 su icono puede estar oculto en **^** y que ya puedes abrir Lovense Connect. Solo aparece tras esta instalación, no tras una actualización ni al iniciar sesión.

### Actualizaciones

Dongleless consulta las [Releases](../../releases) de este repositorio unos 90 segundos después de iniciarse y luego cada 6 horas. Si una consulta falla, por ejemplo porque todavía no hay internet, lo vuelve a intentar al cabo de 1, 5, 15 y 60 minutos, y después regresa a cada 6 horas. Usa la configuración de internet de Windows, incluido tu proxy si tienes uno. Cuando hay una versión más nueva, haz clic en el icono: el menú muestra **Actualización disponible: instalar y reiniciar**. No se descarga nada hasta que lo eliges. Entonces Dongleless descarga el nuevo instalador en `%LOCALAPPDATA%\Dongleless` y lo comprueba con la clave pública minisign y la versión de la release antes de ejecutar nada. Un instalador que no coincide con la clave, o que se hizo para otra versión, se borra y nunca se ejecuta; el icono sigue funcionando y vuelve a ofrecer la actualización. Un instalador que coincide se ejecuta con una ventana de progreso y sin preguntas: cierra Dongleless y Lovense Connect, instala la actualización y vuelve a iniciar Dongleless.

### Actualizar desde 0.4 o anterior

Dongleless 0.4 y las versiones anteriores usaban otro instalador, que ponía el programa en `C:\Program Files\Dongleless` y lo iniciaba para todos los usuarios al iniciar sesión. Cuando el instalador encuentra esa versión antigua, ejecuta primero su desinstalador, que pide permiso de administrador. Si lo rechazas, el instalador se detiene sin instalar nada, así que nunca se inician dos copias de Dongleless al iniciar sesión.

### Actualizar desde 0.2

Dongleless 0.2 instalaba el controlador de puertos serie virtuales com0com y un par de puertos virtuales. Dongleless [0.4](https://github.com/aeternus-oss/dongleless/releases/tag/v0.4.0) los quita cuando se instala encima de 0.2, pero solo si los puso el instalador de Dongleless; un com0com que instalaste tú se queda como estaba. Si todavía tienes 0.2, instala primero 0.4 encima, luego desinstala 0.4 e instala esta versión. Dongleless funciona sin el controlador en cualquier caso.

## Uso

1. Desconecta el dongle real de Lovense si tienes uno.
2. Abre Lovense Connect como siempre. Dongleless lo cierra y lo vuelve a abrir una vez, con un puerto de depuración, para poder desbloquearlo. Es normal.
3. Cuando el icono de Dongleless junto al reloj diga **Listo**, elige **Add Toy(s)** en Connect. Connect busca por Bluetooth.

### El icono

El icono de Dongleless está junto al reloj: un cuadrado rosa con un punto blanco y líneas de onda a cada lado, como una señal de Bluetooth. En Windows 11 puede estar oculto en **^** junto al reloj; haz clic en **^** para verlo y arrástralo a la barra de tareas para tenerlo siempre a la vista.

Una pequeña insignia sobre el icono muestra su estado. Cada estado tiene su propia forma, así que no necesitas distinguir colores. Pasa el puntero sobre el icono para leer el mensaje, o haz clic en él (botón izquierdo o derecho) para abrir su menú, que muestra el mismo mensaje.

| Insignia | El icono dice | Qué hacer |
| --- | --- | --- |
| Marca de verificación | Listo | En Lovense Connect, elige Add Toy(s). |
| Reloj de arena | Esperando a Lovense Connect | Abre Lovense Connect y espera unos segundos. |
| Guion | Lovense Connect no está instalado | Instala Lovense Connect y ábrelo. |
| Cruz | Algo salió mal | Cierra Lovense Connect, espera unos segundos y vuelve a abrirlo. |

Si vuelves a abrir Dongleless mientras ya se está ejecutando, por ejemplo desde el menú Inicio, no aparece un segundo icono. El icono muestra una notificación que dice que Dongleless ya se está ejecutando y dónde encontrarlo: junto al reloj o en **^**.

Para detenerlo, haz clic en el icono y elige **Salir**. Dongleless cierra primero Lovense Connect, así tus juguetes se desconectan, y luego termina. Vuelve a iniciarse la próxima vez que inicies sesión, o desde **Dongleless** en el menú Inicio.

### Lovense Cam Extension

La extensión Lovense Cam Extension del navegador le pregunta a Connect, a través de su API local, si hay un adaptador conectado. Una vez que Dongleless desbloqueó Connect, esa API informa la identidad de dongle de arriba, así que el **Toy Status** de la extensión muestra el juguete conectado. Para comprobarlo, abre Connect bajo Dongleless, conecta tu juguete y luego abre la extensión: Toy Status debería mostrar el juguete.

**Límite conocido:** Dongleless solo completa la identidad del adaptador. Si la extensión comprueba algo más que solo da un dongle real, puede seguir diciendo que no hay adaptador conectado. Esta comprobación se hace a mano, no en las pruebas, así que una actualización de Connect o de la extensión puede cambiar el resultado.

## Idiomas

Dongleless habla inglés, español, portugués de Brasil, ruso, francés, alemán, japonés, italiano, polaco, coreano, chino simplificado y rumano. El inglés y el español están escritos a mano; los demás son traducciones automáticas, y las correcciones son bienvenidas.

El icono sigue los idiomas para mostrar de Windows, en el orden en que Windows los lista: primero el idioma exacto (`pt-BR`), luego el idioma base (`pt`) y luego otra variante del mismo idioma (el portugués de Portugal recibe portugués de Brasil). El chino de China o de Singapur, o cualquier chino simplificado, recibe chino simplificado; las demás variantes de chino se omiten. Si nada coincide, usa inglés. Una frase que falte en una traducción se muestra en inglés.
El instalador pregunta su idioma al empezar y muestra cada página en el idioma que elijas.

Para cambiar el idioma del icono, haz clic en él, abre **Idioma** y elige uno. El menú, el mensaje del icono y sus notificaciones cambian al momento. **Igual que Windows** vuelve a seguir los idiomas para mostrar de Windows.

Si algo falla, el registro está en `%LOCALAPPDATA%\Dongleless\dongleless.log`. Adjúntalo cuando informes de un problema.

## Comandos

Dongleless se instala en `%LOCALAPPDATA%\Programs\Dongleless`, salvo que elijas otra carpeta. Además de iniciar el icono, `Dongleless.exe` acepta estos comandos. Es un programa con ventanas, así que desde PowerShell ejecútalo con `Start-Process -Wait` para ver su código de salida:

```powershell
(Start-Process "$env:LOCALAPPDATA\Programs\Dongleless\Dongleless.exe" -ArgumentList "inspect-connect" -Wait -PassThru).ExitCode
```

| Comando | Qué hace |
| --- | --- |
| `inspect-connect` | Escribe `%LOCALAPPDATA%\Dongleless\connect-inspection.json`, que describe cómo está construido Lovense Connect y por dónde llega al dongle. Solo lee: nunca cambia, reinicia ni cierra Connect. Ejecútalo mientras Connect funciona bajo Dongleless y adjunta el archivo cuando informes de que Connect cambió. |
| `--quit` | Cierra el icono de Dongleless que esté abierto y un Lovense Connect que siga con su puerto de depuración, como hace **Salir**. Lo usan el instalador y el desinstalador. |

## Desinstalación

Abre **Configuración > Aplicaciones > Aplicaciones instaladas**, busca **Dongleless** y elige **Desinstalar**.

Esto detiene Dongleless y quita el programa, sus accesos directos y la entrada de inicio de sesión. Conserva `%LOCALAPPDATA%\Dongleless`, que guarda el registro; borra esa carpeta tú si no la quieres. Si Lovense Connect sigue abierto con el puerto de depuración que abrió Dongleless, la desinstalación lo cierra, como hace **Salir**, así tus juguetes se desconectan; la próxima vez que abras Connect se inicia de forma normal. Un Connect sin puerto de depuración se queda como está.

## Avanzado: comprobar la descarga (opcional)

No necesitas esto para instalar Dongleless. Úsalo si quieres confirmar que tu archivo es el que publicó este repositorio. Descarga `SHA256SUMS` de la misma [release](../../releases).

Cada release incluye `SHA256SUMS`, las sumas SHA-256 del instalador, de su archivo minisign `Dongleless-Setup-<versión>.exe.minisig` y de `dongleless-<versión>.spdx.json`, la lista de materiales de software (SBOM) SPDX del código fuente y sus crates de Rust fijados. Para comprobar el instalador con ese archivo, en PowerShell, en la carpeta donde guardaste los dos archivos:

```powershell
(Get-FileHash .\Dongleless-Setup-<versión>.exe -Algorithm SHA256).Hash
Get-Content .\SHA256SUMS
```

Los dos hashes deben ser iguales (no importan las mayúsculas). En Linux o macOS, `sha256sum -c SHA256SUMS --ignore-missing` lo comprueba por ti.

Las releases compiladas mientras este repositorio es público tienen además una atestación de procedencia de compilación, que demuestra que el instalador lo compiló el flujo de trabajo de este repositorio. GitHub ofrece atestaciones a repositorios privados solo en Enterprise Cloud, así que las releases compiladas mientras el repositorio era privado no tienen ninguna; para ellas, `SHA256SUMS` es la única comprobación. Cuando una release tiene atestación, compruébala con la [CLI de GitHub](https://cli.github.com/):

```
gh attestation verify Dongleless-Setup-<versión>.exe --repo aeternus-oss/dongleless
```

La consulta de actualizaciones usa el archivo `.minisig` con esta clave pública, que también puedes usar tú con una versión de [minisign](https://jedisct1.github.io/minisign/) que lea claves poscuánticas:

```
minisign -Vm Dongleless-Setup-<versión>.exe -P U0y0xTOCa+O/8DU+sr4RJsteUe6O2BymzSygsJkGm+6Ajeh7omIOujWQ
```

Su comentario de confianza debe ser `version:<versión>`, la versión de la release.

## Riesgos

**Lovense Connect funciona con un puerto de depuración mientras Dongleless está activo.** Para pasar Connect a Bluetooth, Dongleless lo reinicia con un puerto de depuración remota, que permite a los programas del mismo PC controlar Connect. El puerto escucha solo en tu propio PC (127.0.0.1), nunca en la red, y su número cambia cada vez. Cualquier programa que ya se esté ejecutando en tu PC podría usarlo mientras Connect está abierto. Dongleless solo lo usa para desbloquear Connect: elegir Bluetooth, informar la identidad de dongle, reparar las tarjetas de los juguetes y ocultar los avisos del dongle. Si eso no es aceptable en tu PC, no uses Dongleless.

**Puede dejar de funcionar tras una actualización de Lovense Connect.** Dongleless depende de cómo funciona Connect por dentro hoy. Busca las piezas que necesita en lugar de fiarse de un número de versión, y si faltan el icono dice que algo salió mal, pero una actualización puede romperlo igualmente.

## Code signing policy

Roles: el mantenedor de este repositorio es el autor, el revisor y el aprobador de cada cambio. Cada cambio llega a `main` mediante una pull request que pasa las comprobaciones `zizmor`, `build` y `secrets`, y nadie puede hacer force-push a `main` ni borrarla. Las releases las compila solo `.github/workflows/build.yml` a partir de una etiqueta `v*`, nunca en un ordenador personal.

Las releases de Dongleless no llevan ninguna firma de código hoy. Puedes comprobar una descarga como se describe en [Avanzado: comprobar la descarga](#avanzado-comprobar-la-descarga-opcional).

Privacidad: Dongleless no recopila ningún dato; solo se comunica con Lovense Connect en 127.0.0.1 y con GitHub para buscar y descargar actualizaciones. Solo llega a GitHub en `api.github.com`, `github.com` y `*.githubusercontent.com`, no tiene telemetría y no abre ninguna otra conexión. Consulta la [política de privacidad](PRIVACY_POLICY.md).

Para informar de una vulnerabilidad, consulta [SECURITY.md](SECURITY.md).

## Licencia

Dongleless se publica bajo la [Licencia MIT](LICENSE). Consulta [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) para los componentes incluidos, con enlaces a su código fuente.

## Para desarrolladores

Dongleless es un único programa en Rust, `Dongleless.exe`, con su código en `src/`. `cargo build --release --target x86_64-pc-windows-msvc` lo compila; sin comando inicia el programa del icono, `inspect-connect` escribe el informe de inspección descrito en [Comandos](#comandos) y `--version` muestra su versión. `tray --welcome` inicia el icono y muestra la ventana de bienvenida, que pide el instalador tras una instalación interactiva, y `--quit` cierra el icono abierto para el instalador y el desinstalador. `.github/workflows/build.yml` compila el programa en un runner de Windows con Cargo y lo empaqueta con [Inno Setup](https://jrsoftware.org/isinfo.php) en `Dongleless-Setup-<versión>.exe`, con su archivo `.minisig`; en las pull requests como artefacto y en las etiquetas `v*` como recursos de la release. El instalador añade y quita la entrada de inicio de sesión `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`. La consulta de actualizaciones está en `src/update.rs`: lee `releases/latest` de la API de GitHub con la pila HTTP del propio Windows (WinHTTP), solo sigue redirecciones a hosts de GitHub y ejecuta un instalador descargado solo después de que `minisign-verify` lo acepte para la versión ofrecida. La compilación falla si `Dongleless.exe` pesa más de 6 MiB.

Las pruebas usan simulaciones, así que también se ejecutan en Linux; las pruebas que ejecutan el desbloqueo en una página simulada de Connect necesitan además `node`, y pasan sin ejecutarlo si `node` no está instalado. Antes de una pull request, ejecuta:

```
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo fmt --check
cargo deny check
```

Las tareas de compilación están en el crate `xtask`, como `cargo run -p xtask -- size-gate <archivo>`. `THIRD_PARTY_NOTICES.md` lo genera [cargo-about](https://github.com/EmbarkStudios/cargo-about) a partir de `about.toml` y `about.hbs`; después de cambiar una dependencia, regéneralo y confírmalo, porque la compilación falla mientras esté desactualizado:

```
cargo about generate --locked about.hbs -o THIRD_PARTY_NOTICES.md
```

### Traducciones

Cada idioma tiene una carpeta en `locales/` con el nombre de su etiqueta (`en`, `pt-BR`, `zh-Hans`, ...) y el archivo [Fluent](https://projectfluent.org/) `tray.ftl` para el icono. El inglés es la referencia: cada archivo tiene las mismas claves y los mismos marcadores que `en`, y cada texto cabe en 127 caracteres. Los archivos traducidos automáticamente empiezan con `# Machine-translated. Corrections welcome.` Las pruebas comprueban todo esto. El programa incluye los archivos `tray.ftl` al compilarse.
