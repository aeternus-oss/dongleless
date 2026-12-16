[English](README.md) | Español

# Dongleless

Usa Lovense Connect en Windows con el Bluetooth de tu propio PC, sin el dongle USB de Lovense.

Dongleless es un proyecto independiente. No está afiliado a Lovense, ni respaldado ni soportado por Lovense. "Lovense" y "Lovense Connect" son nombres de su propietario y se usan aquí solo para decir con qué programa funciona Dongleless.

## Cómo funciona

Lovense Connect para Windows busca su dongle USB en los puertos serie del PC. Dongleless crea un par de puertos serie virtuales con el controlador com0com y responde en uno de ellos como lo haría el dongle, así Connect termina de arrancar. Luego le indica a Connect que busque los juguetes por el Bluetooth del PC en lugar de hacerlo a través del dongle.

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
4. Sigue el instalador. Instala:
   - Dongleless, que se inicia solo cada vez que inicias sesión en Windows.
   - El controlador de puertos serie virtuales com0com, versión 2.2.2.0, si no está instalado ya.
   - Un par de puertos virtuales en dos números COM libres.
5. Windows puede preguntar si quieres instalar software de dispositivo de **Steven William Hatchett**. Es el editor que firmó este controlador com0com. Elige **Instalar**.
6. Al final, deja marcada la casilla **Ejecutar Dongleless** y elige **Finalizar**.

Antes de instalar com0com, el instalador ejecuta `Dongleless.exe setup check`. Si Windows aplica en este PC una directiva de controladores que no permite com0com, el instalador lo indica y no instala ni com0com ni el par de puertos. Dongleless no puede funcionar en ese PC; consulta [Riesgos](#riesgos).

Ejecuta el instalador otra vez cuando quieras para reparar los puertos. Ejecutarlo dos veces no cambia nada de lo que ya está en su sitio.

## Uso

1. Desconecta el dongle real de Lovense si tienes uno.
2. Abre Lovense Connect como siempre. La primera vez, Dongleless lo cierra y lo vuelve a abrir una vez para poder comunicarse con él. Es normal.
3. Cuando el icono de Dongleless junto al reloj diga **Listo**, elige **Add Toy(s)** en Connect. Connect busca por Bluetooth.

El icono te dice lo que está pasando. Pasa el puntero sobre él, o haz clic, para leer el mensaje:

| El icono dice | Qué hacer |
| --- | --- |
| Listo | En Lovense Connect, elige Add Toy(s). |
| Esperando a Lovense Connect | Abre Lovense Connect y espera unos segundos. |
| Lovense Connect no está instalado | Instala Lovense Connect y ábrelo. |
| Windows bloqueó el controlador com0com | Reinicia el PC. Si sigue así, Dongleless no puede funcionar en este PC. Consulta [Riesgos](#riesgos). |
| Falta el puerto virtual | Ejecuta otra vez el instalador de Dongleless. |
| Algo salió mal | Cierra Lovense Connect, espera unos segundos y vuelve a abrirlo. |

Para detenerlo, haz clic derecho en el icono y elige **Salir**. Dongleless cierra primero Lovense Connect, así tus juguetes se desconectan, y luego termina. Vuelve a iniciarse la próxima vez que inicies sesión, o desde **Dongleless** en el menú Inicio.

## Idiomas

Dongleless habla inglés, español, portugués de Brasil, ruso, francés, alemán, japonés, italiano, polaco, coreano, chino simplificado y rumano. El inglés y el español están escritos a mano; los demás son traducciones automáticas, y las correcciones son bienvenidas.

- **El icono** sigue los idiomas para mostrar de Windows, en el orden en que Windows los lista: primero el idioma exacto (`pt-BR`), luego el idioma base (`pt`) y luego otra variante del mismo idioma (el portugués de Portugal recibe portugués de Brasil). El chino de China o de Singapur, o cualquier chino simplificado, recibe chino simplificado; las demás variantes de chino se omiten. Si nada coincide, usa inglés. Una frase que falte en una traducción se muestra en inglés.
- **El instalador** usa los mismos idiomas, salvo el rumano, que Inno Setup no traduce de forma oficial: en un Windows en rumano funciona en inglés. Si ninguno de sus idiomas coincide con el idioma para mostrar de Windows, pregunta cuál usar. Cuando lo ejecutas otra vez, conserva el idioma que elegiste la primera vez.

Si algo falla, el registro está en `%LOCALAPPDATA%\Dongleless\dongleless.log`. Adjúntalo cuando informes de un problema.

## Comandos

Dongleless se instala en `C:\Program Files\Dongleless`. Además de iniciar el icono, `Dongleless.exe` acepta estos comandos. Es un programa con ventanas, así que desde PowerShell ejecútalo con `Start-Process -Wait` para ver su código de salida:

```powershell
(Start-Process "$env:ProgramFiles\Dongleless\Dongleless.exe" -ArgumentList "setup", "check" -Wait -PassThru).ExitCode
```

| Comando | Qué hace |
| --- | --- |
| `setup check` | Termina con 3 cuando `citool -lp -json` muestra que Windows aplica una directiva de controladores y com0com no funciona, y con 0 en los demás casos. El instalador lo ejecuta antes de instalar com0com. No cambia nada. |
| `inspect-connect` | Escribe `%LOCALAPPDATA%\Dongleless\connect-inspection.json`, que describe cómo está construido Lovense Connect y por dónde llega al dongle. Solo lee: nunca cambia, reinicia ni cierra Connect. Ejecútalo mientras Connect funciona bajo Dongleless y adjunta el archivo cuando informes de que Connect cambió. |

## Comprobar la descarga

Cada release incluye `SHA256SUMS`, las sumas SHA-256 del instalador y de `dongleless-<versión>.spdx.json`, la lista de materiales de software (SBOM) SPDX del entorno de compilación. Comprueba siempre el instalador con ese archivo antes de ejecutarlo. En PowerShell, en la carpeta donde guardaste los dos archivos:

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

Esto detiene Dongleless y quita el programa, su entrada de inicio de sesión y el par de puertos que creó. Quita com0com solo si lo instaló el instalador de Dongleless. Si ya tenías com0com, se queda como estaba. Lovense Connect no se toca.

## Riesgos

**Windows puede bloquear el controlador com0com.** com0com es un controlador de kernel. La compilación 2.2.2.0 que instala Dongleless está firmada con un certificado de 2010, dentro del antiguo programa de firma cruzada de Microsoft. Windows 11 24H2 y posteriores están retirando la confianza en esos controladores salvo que Microsoft los permita, y no está documentado si com0com está permitido. Si Windows lo bloquea, o aplica una directiva de controladores que no lo permite, el instalador y el icono lo indican, y Dongleless no puede funcionar en ese PC. No desactives funciones de seguridad de Windows para evitarlo: eso debilita la seguridad de todo el PC. Desinstala Dongleless en su lugar.

Fuentes: [Kernel-mode code signing policy](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-), [Removing trust for the cross-signed driver program](https://techcommunity.microsoft.com/blog/windows-itpro-blog/advancing-windows-driver-security-removing-trust-for-the-cross-signed-driver-pro/4504818).

**Lovense Connect funciona con un puerto de depuración mientras Dongleless está activo.** Para pasar Connect a Bluetooth, Dongleless lo reinicia con un puerto de depuración remota, que permite a los programas del mismo PC controlar Connect. El puerto escucha solo en tu propio PC (127.0.0.1), nunca en la red, y su número cambia cada vez. Cualquier programa que ya se esté ejecutando en tu PC podría usarlo mientras Connect está abierto. Dongleless solo lo usa para elegir Bluetooth. Si eso no es aceptable en tu PC, no uses Dongleless.

**Puede dejar de funcionar tras una actualización de Lovense Connect.** Dongleless depende de cómo se comporta Connect hoy. Una actualización puede cambiarlo.

## Licencia

Dongleless se publica bajo la [Licencia MIT](LICENSE). com0com es software libre bajo la GNU General Public License, versión 2; consulta [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) para ese y los demás componentes incluidos, con enlaces a su código fuente.

## Para desarrolladores

El programa está en `dongleless/`; `python -m dongleless` inicia el programa del icono y `python -m dongleless setup install|uninstall` crea o quita el par de puertos (el código de salida 3 significa que Windows bloqueó el controlador); `setup check` e `inspect-connect` se describen en [Comandos](#comandos). El script del instalador es `installer/dongleless.iss`; `.github/workflows/build.yml` lo compila en un runner de Windows con PyInstaller e Inno Setup, en las pull requests (como artefacto) y en las etiquetas `v*` (como recurso de la release).

```
uv run --with pytest --with pyserial pytest -q
uvx ruff check .
```

### Traducciones

Cada idioma tiene una carpeta en `locales/` con el nombre de su etiqueta (`en`, `pt-BR`, `zh-Hans`, ...) y dos archivos [Fluent](https://projectfluent.org/): `tray.ftl` para el icono e `installer.ftl` para los mensajes propios del instalador. El inglés es la referencia: cada archivo tiene las mismas claves y los mismos marcadores (`{ $code }`, `{ $log }`) que `en`, los textos del icono caben en 127 caracteres, y en `installer.ftl` `\n` empieza una línea nueva. Los archivos traducidos automáticamente empiezan con `# Machine-translated. Corrections welcome.` Las pruebas comprueban todo esto.

El instalador no lee los archivos `.ftl` por sí mismo: `installer/generate_messages.py` los escribe en `installer/messages.iss`, que `installer/dongleless.iss` incluye. Después de cambiar un `installer.ftl`, regenéralo y confirma los dos; las pruebas fallan mientras esté desactualizado:

```
uv run installer/generate_messages.py
```

En el instalador solo entran los idiomas con traducción oficial de Inno Setup 7, listados en `OFFICIAL_INNO_LANGUAGES` en ese script.

### Sonda de detección

`sniff.py` hace de dongle en un par de puertos com0com, registra todo lo que envía Lovense Connect y responde solo lo justo para que siga hablando. No llega a ningún juguete. Necesita un par de puertos cuyo lado de Connect esté en la clase `Ports`, que `python -m dongleless setup install` crea y registra en `%PROGRAMDATA%\Dongleless\ports.json`. Cierra primero Dongleless, ya que mantiene abierto el lado del programa, y luego pasa ese lado (`program_side`) a la sonda:

```
uv run sniff.py --port COM11
```

| Opción | Efecto |
| --- | --- |
| `--port COM21` | Escucha en otro puerto en lugar de `COM11` |
| `--log RUTA` | Escribe el registro en otro sitio. Por defecto es `sniff.log` en la carpeta actual, y cada ejecución lo amplía |
| `--listen-only` | Registra sin responder nunca |

Pulsa **Ctrl+C** para detenerla. Muestra los bytes recibidos, los valores `func` vistos, un veredicto y la ruta del registro:

| Veredicto | Significado |
| --- | --- |
| `nothing received` | Connect nunca escribió en el puerto. Revisa el par y que la sonda esté en su otro extremo, y luego reinicia Connect |
| `data received, but no DeviceType; request` | Algo escribió en el puerto pero nunca pidió el dongle. Guarda el registro |
| `Connect asked for the dongle` | Connect envió `DeviceType;` pero no siguió ninguna petición JSON a la respuesta. Es lo esperado con `--listen-only` |
| `Connect accepted the dongle` | Connect envió una petición JSON tras la respuesta `D:`, así que trata la sonda como un dongle |

### Notas del protocolo

Observado en Lovense Connect 1.9.11, leído por interoperabilidad, y en el soporte de dongle de [Buttplug](https://github.com/buttplugio/buttplug) (BSD-3).

- Connect prueba todos los puertos serie, sin filtro de VID/PID, a 115200 8N1 y escribe `DeviceType;\r\n`.
- Acepta como dongle una respuesta que empiece por `D:` (dongle actual) o `A:`, `B:`, `C:` (el antiguo).
- Pregunta a su servidor si la versión de la respuesta a `DeviceType;` (el segundo campo) tiene una actualización de firmware. A la versión 99 se le ofrece el firmware 107; a la 107 no se le ofrece nada, así que es la que informa la sonda. Si Lovense publica un firmware más nuevo, sube el número. Con una versión más antigua, Connect envía `{"type":"usb","func":"DFU"}`, muestra "Your dongle's drivers are being updated" y escribe datos binarios en el puerto. Con la sonda no hay hardware que actualizar; deja que se agote el tiempo.
- Los mensajes JSON van separados por saltos de línea: `usb` (`init`, `search`, `stopSearch`) y `toy` (`search`, `stopSearch`, `statuss`, `command`).

La sonda responde con líneas terminadas en `\r\n`:

| Recibido | Respuesta |
| --- | --- |
| `DeviceType;`, también tras bytes binarios en la misma línea | `D:107:AABBCCDDEEFF;` |
| JSON `init` | mismos `type` y `func`, `"result":100` |
| JSON `search` | mismos `type` y `func`, `"result":205` |
| JSON `stopSearch` | mismos `type` y `func`, `"result":206` |
| `DFU` y cualquier otra cosa | ninguna |
