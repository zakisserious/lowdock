# The helper for KDE Plasma. Not needed on Hyprland.
protocols ?= /usr/share/plasma-wayland-protocols
CFLAGS ?= -O2 -g
CFLAGS += -std=gnu11 -Wall -Wextra -Wno-unused-parameter
LIBS = -lwayland-client -lsystemd -lpthread

lowdock-kwin: lowdock-kwin.c window-client.h window.c desktop-client.h desktop.c
	$(CC) $(CPPFLAGS) $(CFLAGS) $(LDFLAGS) -o $@ lowdock-kwin.c window.c desktop.c $(LIBS)

window-client.h: $(protocols)/plasma-window-management.xml
	wayland-scanner client-header $< $@
window.c: $(protocols)/plasma-window-management.xml
	wayland-scanner private-code $< $@
desktop-client.h: $(protocols)/org-kde-plasma-virtual-desktop.xml
	wayland-scanner client-header $< $@
desktop.c: $(protocols)/org-kde-plasma-virtual-desktop.xml
	wayland-scanner private-code $< $@

clean:
	$(RM) lowdock-kwin window-client.h window.c desktop-client.h desktop.c

.PHONY: clean
