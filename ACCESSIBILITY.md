# Accessibility

Dongleless is an icon next to the clock, its menu, a welcome window and notifications, all drawn by Windows. This page says what works and what is known to fall short.

## Keyboard

1. Press **Windows + B** to focus the notification area.
2. Move with the arrow keys to the Dongleless icon. On Windows 11 it may be inside the **^** menu: press **Enter** on **^** first.
3. Press **Enter** or the context menu key (**Shift + F10**) to open the menu.
4. Use the arrow keys and **Enter** to choose, or **Esc** to close.

## Screen readers

The accessible name of the icon is its tooltip, which is the current status message, such as "Waiting for Lovense Connect. Open it and wait a few seconds." The first menu item repeats it. The menu, the welcome window and the notifications are standard Windows controls, so screen readers read them as they read the rest of Windows. No formal screen reader test is part of the release checks.

## Icon and color

Each state has its own badge shape (check mark, hourglass, dash, cross), so color is never the only cue, and the same state is always available as text. The icon is drawn at the small-icon size Windows asks for at your display scaling.

Known limit: the white shapes are on colored backgrounds whose contrast differs. The hourglass on amber is the weakest, at about 2.3:1, below the 3:1 that WCAG asks of graphics. The text in the tooltip and the menu does not depend on it.

## Report a barrier

Open a [bug report](https://github.com/aeternus-oss/dongleless/issues/new/choose) and say what you could not do, which assistive technology and Windows version you use, and what you expected.
