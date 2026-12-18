[English](README.md) | Español

<div align="center">

<img src="assets/dongleless.svg" width="96" alt="">

# Dongleless

**Usa Lovense Connect en Windows sin el dongle USB.**

[![Build](https://github.com/aeternus-oss/dongleless/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/aeternus-oss/dongleless/actions/workflows/build.yml)
[![Última release](https://img.shields.io/github/v/release/aeternus-oss/dongleless)](https://github.com/aeternus-oss/dongleless/releases/latest)
[![Licencia](https://img.shields.io/github/license/aeternus-oss/dongleless)](LICENSE)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/aeternus-oss/dongleless/badge)](https://scorecard.dev/viewer/?uri=github.com/aeternus-oss/dongleless)
[![Descargas totales](https://img.shields.io/github/downloads/aeternus-oss/dongleless/total)](https://github.com/aeternus-oss/dongleless/releases)

[Descargar](https://github.com/aeternus-oss/dongleless/releases/latest) · [Guía del usuario](docs/user-guide.es.md) · [Política de privacidad](PRIVACY_POLICY.md) · [Cambios](CHANGELOG.md) · [Seguridad](SECURITY.md)

</div>

## Qué hace

Lovense Connect para Windows ya puede llegar a los juguetes por el Bluetooth de tu propio PC, pero se detiene en una comprobación del dongle USB de Lovense. Dongleless desbloquea Connect en su memoria mientras está abierto, así puedes usar tus juguetes sin el dongle.

- Elige el modo Bluetooth, le dice a Connect que hay un dongle conectado y oculta la comprobación del adaptador y el aviso de actualización del dongle.
- Hace que el interruptor de la tarjeta de un juguete busque por Bluetooth, y muestra en la tarjeta si el juguete está conectado.
- No instala ningún controlador, ni puerto serie virtual, ni dongle falso.
- Nunca cambia los archivos ni los accesos directos de Lovense, y nunca envía comandos a tus juguetes.
- Muestra su estado en un icono junto al reloj, en 12 idiomas.
- Busca actualizaciones e instala una solo cuando tú lo eliges.

## Requisitos

- Windows 10 u 11, de 64 bits (x64). Windows en Arm no está soportado.
- Bluetooth en el PC, encendido.
- [Lovense Connect](https://www.lovense.com/) para Windows, instalado para tu usuario.

## Instalación

1. Descarga `Dongleless-Setup-<versión>.exe` desde la página de [Releases](https://github.com/aeternus-oss/dongleless/releases).
2. Ejecútalo y elige su idioma. Instala Dongleless solo para tu usuario, así que Windows no pide permiso de administrador.
3. Si Windows muestra una ventana azul **Windows protegió tu PC** (SmartScreen), elige **Más información** y luego **Ejecutar de todas formas**. El instalador no tiene firma de código, así que Windows todavía no conoce a su editor. Hazlo solo con un archivo que descargaste de la página de Releases de este repositorio. Si quieres estar más seguro, puedes [comprobar la descarga](docs/user-guide.es.md#comprobar-la-descarga).
4. En la última página, deja marcada la opción de abrir Dongleless.

Estas instrucciones describen la versión 0.6.0. La [guía del usuario](docs/user-guide.es.md#instalación) tiene todos los detalles, incluido cómo actualizar desde una versión anterior.

## Uso

1. Desconecta el dongle real de Lovense si tienes uno.
2. Abre Lovense Connect como siempre. Dongleless lo cierra y lo vuelve a abrir una vez. Es normal.
3. Cuando el icono de Dongleless junto al reloj diga **Listo**, elige **Add Toy(s)** en Connect.

La [tabla del icono](docs/user-guide.es.md#el-icono) explica qué significa cada estado y qué hacer.

## Riesgos

**Lovense Connect funciona con un puerto de depuración mientras Dongleless está activo.** Para pasar Connect a Bluetooth, Dongleless lo reinicia con un puerto de depuración remota, que permite a los programas del mismo PC controlar Connect. El puerto escucha solo en tu propio PC (127.0.0.1), nunca en la red, y su número cambia cada vez. Cualquier programa que ya se esté ejecutando en tu PC podría usarlo mientras Connect está abierto. Dongleless solo lo usa para desbloquear Connect: elegir Bluetooth, informar la identidad de dongle, reparar las tarjetas de los juguetes y ocultar los avisos del dongle. Si eso no es aceptable en tu PC, no uses Dongleless.

**Puede dejar de funcionar tras una actualización de Lovense Connect.** Dongleless depende de cómo funciona Connect por dentro hoy. Busca las piezas que necesita en lugar de fiarse de un número de versión, y si faltan el icono dice que algo salió mal, pero una actualización puede romperlo igualmente.

## Documentación

La [guía del usuario](docs/user-guide.es.md) explica:

- [La instalación y cómo actualizar desde versiones anteriores](docs/user-guide.es.md#instalación) y [las actualizaciones](docs/user-guide.es.md#actualizaciones)
- [El uso](docs/user-guide.es.md#uso), [el icono](docs/user-guide.es.md#el-icono) y la [Lovense Cam Extension](docs/user-guide.es.md#lovense-cam-extension)
- [Los idiomas](docs/user-guide.es.md#idiomas), [los comandos](docs/user-guide.es.md#comandos) y [la desinstalación](docs/user-guide.es.md#desinstalación)
- [Cómo comprobar la descarga](docs/user-guide.es.md#comprobar-la-descarga) y [cómo informar de un problema](docs/user-guide.es.md#informar-de-un-problema)

## Code signing policy

Roles: el mantenedor de este repositorio es el autor, el revisor y el aprobador de cada cambio. Cada cambio llega a `main` mediante una pull request que pasa las comprobaciones `zizmor`, `build` y `secrets`, y nadie puede hacer force-push a `main` ni borrarla. Las releases las compila solo `.github/workflows/build.yml` a partir de una etiqueta `v*`, nunca en un ordenador personal.

Las releases de Dongleless no llevan ninguna firma de código hoy. Puedes comprobar una descarga como se describe en [Comprobar la descarga](docs/user-guide.es.md#comprobar-la-descarga).

Privacidad: Dongleless no recopila ningún dato; solo se comunica con Lovense Connect en 127.0.0.1 y con GitHub para buscar y descargar actualizaciones. Solo llega a GitHub en `api.github.com`, `github.com` y `*.githubusercontent.com`, no tiene telemetría y no abre ninguna otra conexión. Consulta la [política de privacidad](PRIVACY_POLICY.md).

Para informar de una vulnerabilidad, consulta [SECURITY.md](SECURITY.md).

## Contribuir

Toda ayuda es bienvenida. [CONTRIBUTING](CONTRIBUTING.md) (en inglés) explica cómo informar de un problema, compilar el programa, traducirlo y abrir una pull request.

## Licencia

Dongleless se publica bajo la [Licencia MIT](LICENSE). Consulta [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) para los componentes incluidos, con enlaces a su código fuente.

---

Dongleless es un proyecto independiente. No está afiliado a Lovense, ni respaldado ni soportado por Lovense. "Lovense" y "Lovense Connect" son nombres de su propietario y se usan aquí solo para decir con qué programa funciona Dongleless.
