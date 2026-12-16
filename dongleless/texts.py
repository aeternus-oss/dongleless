"""What the tray says, in English or Spanish by the Windows display language."""

# The low ten bits of a Windows LANGID are the primary language.
PRIMARY_LANGUAGE_MASK = 0x3FF
SPANISH = 0x0A

# The tooltip holds at most 127 characters.
ENGLISH_TEXTS = {
    "ready": "Ready. In Lovense Connect, choose Add Toy(s).",
    "waiting": "Waiting for Lovense Connect. Open it and wait a few seconds.",
    "not_installed": "Lovense Connect is not installed. Install it, then open it.",
    "blocked": "Windows blocked the com0com driver. Restart the PC; if this stays, Dongleless cannot work on this PC.",
    "missing": "The virtual port is missing. Run the Dongleless installer again.",
    "error": "Something went wrong. Close Lovense Connect, wait a few seconds and open it again.",
    "quit": "Quit",
}

SPANISH_TEXTS = {
    "ready": "Listo. En Lovense Connect, elige Add Toy(s).",
    "waiting": "Esperando a Lovense Connect. Ábrelo y espera unos segundos.",
    "not_installed": "Lovense Connect no está instalado. Instálalo y ábrelo.",
    "blocked": "Windows bloqueó el controlador com0com. Reinicia el PC; si sigue así, Dongleless no puede funcionar aquí.",
    "missing": "Falta el puerto virtual. Ejecuta otra vez el instalador de Dongleless.",
    "error": "Algo salió mal. Cierra Lovense Connect, espera unos segundos y vuelve a abrirlo.",
    "quit": "Salir",
}


def for_language(language_id: int) -> dict[str, str]:
    return SPANISH_TEXTS if language_id & PRIMARY_LANGUAGE_MASK == SPANISH else ENGLISH_TEXTS
