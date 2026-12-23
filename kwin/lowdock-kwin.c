// Tells the dock about windows in KDE Plasma, which keeps its window list and window pictures to
// programs that ask for them in their desktop file. See lowdock-kwin.desktop.
//
// Prints JSON lines:
//   {"windows": [...], "stack": [ids, bottom first], "desktops": [...], "desktop": id, "bare": whether
//    the desktop is shown instead of them}
//   {"screens": [...], "focused": name}
//   {"shot": id, "path": file, "width": w, "height": h}, or without a path if it couldn't be taken
// Reads commands, one a line:
//   activate <id> | minimize <id> | close <id> | shot <id> <most pixels wide> | screen <name> <most pixels wide>
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <systemd/sd-bus.h>
#include <unistd.h>
#include <wayland-client.h>

#include "desktop-client.h"
#include "window-client.h"

#define STATE(name) ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_##name
#define MAX_ID 64

struct window {
    struct window *next;
    struct org_kde_plasma_window *handle;
    char id[MAX_ID];
    char *title, *app;
    uint32_t state, pid;
    int32_t x, y;
    uint32_t w, h;
    char desktops[16][MAX_ID];
    int desktop_count;
    bool ready;
};

struct desktop {
    struct desktop *next;
    struct org_kde_plasma_virtual_desktop *handle;
    char id[MAX_ID];
};

static struct window *windows;
static struct desktop *desktops;
static char current_desktop[MAX_ID];
static char *stack; // ids, separated by ";"
static struct org_kde_plasma_window_management *manager;
static struct org_kde_plasma_virtual_desktop_management *desktop_manager;
static bool changed;
static bool bare; // the desktop is shown instead of the windows, which aren't minimized
static pthread_mutex_t printing = PTHREAD_MUTEX_INITIALIZER;

static void *must(void *p)
{
    if (!p) {
        perror("lowdock-kwin");
        exit(1);
    }
    return p;
}

static void set(char **to, const char *from)
{
    free(*to);
    *to = must(strdup(from ? from : ""));
}

static void print_string(const char *s)
{
    putchar('"');
    for (; s && *s; s++) {
        unsigned char c = *s;
        if (c == '"' || c == '\\')
            printf("\\%c", c);
        else if (c < 0x20)
            printf("\\u%04x", c);
        else
            putchar(c);
    }
    putchar('"');
}

static void end_line(void)
{
    putchar('\n');
    if (fflush(stdout))
        exit(0); // the dock has gone
}

static void report(void)
{
    changed = false;
    pthread_mutex_lock(&printing);
    printf("{\"windows\":[");
    const char *comma = "";
    for (struct window *w = windows; w; w = w->next) {
        if (!w->ready || w->state & STATE(SKIPTASKBAR))
            continue;
        printf("%s{\"id\":", comma);
        print_string(w->id);
        printf(",\"appId\":");
        print_string(w->app);
        printf(",\"title\":");
        print_string(w->title);
        printf(",\"active\":%s,\"minimized\":%s,\"fullscreen\":%s,\"attention\":%s,\"pid\":%u,\"x\":%d,\"y\":%d,\"width\":%u,\"height\":%u,\"desktops\":[",
            w->state & STATE(ACTIVE) ? "true" : "false",
            w->state & STATE(MINIMIZED) ? "true" : "false",
            w->state & STATE(FULLSCREEN) ? "true" : "false",
            w->state & STATE(DEMANDS_ATTENTION) ? "true" : "false",
            w->pid, w->x, w->y, w->w, w->h);
        for (int i = 0; i < w->desktop_count; i++) {
            if (i)
                putchar(',');
            print_string(w->desktops[i]);
        }
        printf("]}");
        comma = ",";
    }
    printf("],\"stack\":[");
    if (stack) {
        char *copy = must(strdup(stack)), *save, *id;
        comma = "";
        for (id = strtok_r(copy, ";", &save); id; id = strtok_r(NULL, ";", &save)) {
            printf("%s", comma);
            print_string(id);
            comma = ",";
        }
        free(copy);
    }
    printf("],\"desktop\":");
    print_string(current_desktop);
    printf(",\"bare\":%s}", bare ? "true" : "false");
    end_line();
    pthread_mutex_unlock(&printing);
}

// ---- Windows ----

static void on_title(void *data, struct org_kde_plasma_window *h, const char *title)
{
    struct window *w = data;
    set(&w->title, title);
    changed = true;
}

static void on_app(void *data, struct org_kde_plasma_window *h, const char *app)
{
    struct window *w = data;
    set(&w->app, app);
    changed = true;
}

static void on_state(void *data, struct org_kde_plasma_window *h, uint32_t state)
{
    struct window *w = data;
    w->state = state;
    changed = true;
}

static void on_unmapped(void *data, struct org_kde_plasma_window *h)
{
    struct window *w = data;
    for (struct window **at = &windows; *at; at = &(*at)->next) {
        if (*at == w) {
            *at = w->next;
            break;
        }
    }
    org_kde_plasma_window_destroy(h);
    free(w->title);
    free(w->app);
    free(w);
    changed = true;
}

static void on_initial(void *data, struct org_kde_plasma_window *h)
{
    struct window *w = data;
    w->ready = true;
    changed = true;
}

static void on_geometry(void *data, struct org_kde_plasma_window *h, int32_t x, int32_t y, uint32_t width, uint32_t height)
{
    struct window *w = data;
    w->x = x;
    w->y = y;
    w->w = width;
    w->h = height;
    changed = true;
}

static void on_pid(void *data, struct org_kde_plasma_window *h, uint32_t pid)
{
    struct window *w = data;
    w->pid = pid;
}

static void on_desktop_entered(void *data, struct org_kde_plasma_window *h, const char *id)
{
    struct window *w = data;
    if (w->desktop_count < 16)
        snprintf(w->desktops[w->desktop_count++], MAX_ID, "%s", id);
    changed = true;
}

static void on_desktop_left(void *data, struct org_kde_plasma_window *h, const char *id)
{
    struct window *w = data;
    for (int i = 0; i < w->desktop_count; i++) {
        if (!strcmp(w->desktops[i], id)) {
            memmove(w->desktops[i], w->desktops[i + 1], (size_t)(w->desktop_count - i - 1) * MAX_ID);
            w->desktop_count--;
            break;
        }
    }
    changed = true;
}

static void skip_int(void *data, struct org_kde_plasma_window *h, int32_t n) { }
static void skip_string(void *data, struct org_kde_plasma_window *h, const char *s) { }
static void skip_parent(void *data, struct org_kde_plasma_window *h, struct org_kde_plasma_window *p) { }
static void skip_plain(void *data, struct org_kde_plasma_window *h) { }
static void skip_menu(void *data, struct org_kde_plasma_window *h, const char *a, const char *b) { }
static void skip_geometry(void *data, struct org_kde_plasma_window *h, int32_t x, int32_t y, uint32_t w, uint32_t he) { }

static const struct org_kde_plasma_window_listener window_events = {
    .title_changed = on_title,
    .app_id_changed = on_app,
    .state_changed = on_state,
    .virtual_desktop_changed = skip_int,
    .themed_icon_name_changed = skip_string,
    .unmapped = on_unmapped,
    .initial_state = on_initial,
    .parent_window = skip_parent,
    .geometry = on_geometry,
    .icon_changed = skip_plain,
    .pid_changed = on_pid,
    .virtual_desktop_entered = on_desktop_entered,
    .virtual_desktop_left = on_desktop_left,
    .application_menu = skip_menu,
    .activity_entered = skip_string,
    .activity_left = skip_string,
    .resource_name_changed = skip_string,
    .client_geometry = skip_geometry,
};

static void on_window(void *data, struct org_kde_plasma_window_management *m, uint32_t number, const char *id)
{
    struct window *w = must(calloc(1, sizeof *w));
    snprintf(w->id, sizeof w->id, "%s", id);
    w->handle = org_kde_plasma_window_management_get_window_by_uuid(m, id);
    w->next = windows;
    windows = w;
    org_kde_plasma_window_add_listener(w->handle, &window_events, w);
}

static char *new_stack;

static void on_stack_window(void *data, struct org_kde_plasma_stacking_order *o, const char *id)
{
    char *longer;
    if (asprintf(&longer, "%s%s;", new_stack ? new_stack : "", id) < 0)
        must(NULL);
    free(new_stack);
    new_stack = longer;
}

static void on_stack_done(void *data, struct org_kde_plasma_stacking_order *o)
{
    free(stack);
    stack = new_stack;
    new_stack = NULL;
    org_kde_plasma_stacking_order_destroy(o);
    changed = true;
}

static const struct org_kde_plasma_stacking_order_listener stack_events = {
    .window = on_stack_window,
    .done = on_stack_done,
};

static void ask_stack(void)
{
    struct org_kde_plasma_stacking_order *o = org_kde_plasma_window_management_get_stacking_order(manager);
    org_kde_plasma_stacking_order_add_listener(o, &stack_events, NULL);
}

static void on_stack_changed(void *data, struct org_kde_plasma_window_management *m)
{
    ask_stack();
}

static void on_stack_ids(void *data, struct org_kde_plasma_window_management *m, const char *ids)
{
    set(&stack, ids);
    changed = true;
}

static void on_show_desktop(void *data, struct org_kde_plasma_window_management *m, uint32_t s)
{
    bare = s == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_SHOW_DESKTOP_ENABLED;
    changed = true;
}

static void skip_window(void *data, struct org_kde_plasma_window_management *m, uint32_t id) { }
static void skip_stack(void *data, struct org_kde_plasma_window_management *m, struct wl_array *ids) { }

static const struct org_kde_plasma_window_management_listener manager_events = {
    .show_desktop_changed = on_show_desktop,
    .window = skip_window,
    .stacking_order_changed = skip_stack,
    .stacking_order_uuid_changed = on_stack_ids,
    .window_with_uuid = on_window,
    .stacking_order_changed_2 = on_stack_changed,
};

// ---- Desktops ----

static void desktop_id(void *data, struct org_kde_plasma_virtual_desktop *h, const char *id) { }
static void desktop_name(void *data, struct org_kde_plasma_virtual_desktop *h, const char *name) { }
static void desktop_quiet(void *data, struct org_kde_plasma_virtual_desktop *h) { }
static void desktop_position(void *data, struct org_kde_plasma_virtual_desktop *h, uint32_t n) { }
static void desktop_output(void *data, struct org_kde_plasma_virtual_desktop *h, const char *name) { }

static void on_desktop_activated(void *data, struct org_kde_plasma_virtual_desktop *h)
{
    struct desktop *d = data;
    snprintf(current_desktop, sizeof current_desktop, "%s", d->id);
    changed = true;
}

static const struct org_kde_plasma_virtual_desktop_listener desktop_events = {
    .desktop_id = desktop_id,
    .name = desktop_name,
    .activated = on_desktop_activated,
    .deactivated = desktop_quiet,
    .done = desktop_quiet,
    .removed = desktop_quiet,
    .position = desktop_position,
    .output_entered = desktop_output,
};

static void on_desktop_created(void *data, struct org_kde_plasma_virtual_desktop_management *m, const char *id, uint32_t position)
{
    struct desktop *d = must(calloc(1, sizeof *d));
    snprintf(d->id, sizeof d->id, "%s", id);
    d->handle = org_kde_plasma_virtual_desktop_management_get_virtual_desktop(m, id);
    d->next = desktops;
    desktops = d;
    org_kde_plasma_virtual_desktop_add_listener(d->handle, &desktop_events, d);
}

static void on_desktop_removed(void *data, struct org_kde_plasma_virtual_desktop_management *m, const char *id)
{
    for (struct desktop **at = &desktops; *at; at = &(*at)->next) {
        struct desktop *d = *at;
        if (!strcmp(d->id, id)) {
            *at = d->next;
            org_kde_plasma_virtual_desktop_destroy(d->handle);
            free(d);
            return;
        }
    }
}

static void skip_done(void *data, struct org_kde_plasma_virtual_desktop_management *m) { }
static void skip_rows(void *data, struct org_kde_plasma_virtual_desktop_management *m, uint32_t rows) { }

static const struct org_kde_plasma_virtual_desktop_management_listener desktops_events = {
    .desktop_created = on_desktop_created,
    .desktop_removed = on_desktop_removed,
    .done = skip_done,
    .rows = skip_rows,
};

static uint32_t least(uint32_t a, uint32_t b)
{
    return a < b ? a : b;
}

// Without a graphics card in use, KWin crashes when it's asked for a picture, and takes every window with it.
// It has one if it names formats for buffers on it, which is known before the first picture. Only that much of the
// linux-dmabuf protocol is described here, as nothing else in it is used.
static atomic_bool has_graphics;

static const struct wl_interface *no_types[3];
static const struct wl_message buffer_requests[] = { { "destroy", "", no_types }, { "create_params", "n", no_types } };
static const struct wl_message buffer_events[] = { { "format", "u", no_types }, { "modifier", "3uuu", no_types } };
static const struct wl_interface buffers_interface = { "zwp_linux_dmabuf_v1", 3, 2, buffer_requests, 2, buffer_events };

static void on_format(void *data, struct wl_proxy *buffers, uint32_t format) { has_graphics = true; }
static void on_modifier(void *data, struct wl_proxy *buffers, uint32_t format, uint32_t high, uint32_t low) { has_graphics = true; }
static void (*const buffer_listener[])(void) = { (void (*)(void))on_format, (void (*)(void))on_modifier };

static void on_global(void *data, struct wl_registry *registry, uint32_t name, const char *interface, uint32_t version)
{
    if (!strcmp(interface, org_kde_plasma_window_management_interface.name) && version >= 13) {
        manager = wl_registry_bind(registry, name, &org_kde_plasma_window_management_interface, least(version, 18));
        org_kde_plasma_window_management_add_listener(manager, &manager_events, NULL);
    } else if (!strcmp(interface, org_kde_plasma_virtual_desktop_management_interface.name)) {
        desktop_manager = wl_registry_bind(registry, name, &org_kde_plasma_virtual_desktop_management_interface, least(version, 2));
        org_kde_plasma_virtual_desktop_management_add_listener(desktop_manager, &desktops_events, NULL);
    } else if (!strcmp(interface, buffers_interface.name)) {
        struct wl_proxy *buffers = wl_registry_bind(registry, name, &buffers_interface, least(version, 3));
        wl_proxy_add_listener(buffers, (void (**)(void))buffer_listener, NULL);
    }
}

static void on_global_removed(void *data, struct wl_registry *registry, uint32_t name) { }

static const struct wl_registry_listener registry_events = {
    .global = on_global,
    .global_remove = on_global_removed,
};

// ---- Pictures of windows ----
// Taken one at a time on a thread of their own, as KWin sends the pixels down a pipe

struct shot {
    struct shot *next;
    bool screen; // of a whole screen, by name, rather than a window
    char id[MAX_ID];
    uint32_t most;
};

static struct shot *shots;
static pthread_mutex_t shots_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t shots_wake = PTHREAD_COND_INITIALIZER;
static char picture_dir[256];

static bool read_all(int fd, uint8_t *to, size_t size)
{
    while (size) {
        struct pollfd p = { .fd = fd, .events = POLLIN };
        if (poll(&p, 1, 2000) <= 0)
            return false;
        ssize_t n = read(fd, to, size);
        if (n < 0 && errno == EINTR)
            continue;
        if (n <= 0)
            return false;
        to += n;
        size -= (size_t)n;
    }
    return true;
}

// Shrinks by a whole number, averaging, and writes a PPM. `red` is where red is in a pixel: first or third.
static bool save(const char *path, const uint8_t *from, uint32_t w, uint32_t h, uint32_t stride, int red, uint32_t most, uint32_t *out_w, uint32_t *out_h)
{
    uint32_t by = most && w > most ? (w + most - 1) / most : 1;
    uint32_t ow = w / by, oh = h / by;
    if (!ow || !oh)
        return false;
    uint8_t *to = malloc((size_t)ow * oh * 3), *at = to;
    if (!to)
        return false;
    for (uint32_t y = 0; y < oh; y++) {
        for (uint32_t x = 0; x < ow; x++) {
            uint32_t sum[3] = { 0 };
            for (uint32_t j = 0; j < by; j++) {
                const uint8_t *p = from + (size_t)(y * by + j) * stride + (size_t)x * by * 4;
                for (uint32_t i = 0; i < by; i++, p += 4) {
                    sum[0] += p[red];
                    sum[1] += p[1];
                    sum[2] += p[2 - red];
                }
            }
            for (int c = 0; c < 3; c++)
                *at++ = (uint8_t)(sum[c] / (by * by));
        }
    }
    FILE *f = fopen(path, "wb");
    bool ok = f && fprintf(f, "P6\n%u %u\n255\n", ow, oh) > 0 && fwrite(to, 3, (size_t)ow * oh, f) == (size_t)ow * oh;
    if (f)
        ok = !fclose(f) && ok;
    free(to);
    *out_w = ow;
    *out_h = oh;
    return ok;
}

static bool take(sd_bus *bus, const struct shot *shot, const char *path, uint32_t *out_w, uint32_t *out_h)
{
    int fds[2];
    if (pipe2(fds, O_CLOEXEC))
        return false;
    sd_bus_message *reply = NULL;
    sd_bus_error error = SD_BUS_ERROR_NULL;
    // Decorations are part of where a window is said to be
    int r = sd_bus_call_method(bus, "org.kde.KWin", "/org/kde/KWin/ScreenShot2", "org.kde.KWin.ScreenShot2",
        shot->screen ? "CaptureScreen" : "CaptureWindow", &error, &reply, "sa{sv}h", shot->id, 3,
        "include-decoration", "b", 1, "include-shadow", "b", 0, "native-resolution", "b", 0, fds[1]);
    close(fds[1]);
    static bool told;
    if (r < 0 && !told) {
        fprintf(stderr, "lowdock-kwin: can't picture windows: %s\n", error.message ? error.message : strerror(-r));
        told = true;
    }
    sd_bus_error_free(&error);

    uint32_t w = 0, h = 0, stride = 0, format = 0;
    if (r >= 0 && sd_bus_message_enter_container(reply, 'a', "{sv}") > 0) {
        while (sd_bus_message_enter_container(reply, 'e', "sv") > 0) {
            const char *key;
            sd_bus_message_read(reply, "s", &key);
            uint32_t *to = !strcmp(key, "width") ? &w : !strcmp(key, "height") ? &h : !strcmp(key, "stride") ? &stride : !strcmp(key, "format") ? &format : NULL;
            if (to)
                sd_bus_message_read(reply, "v", "u", to);
            else
                sd_bus_message_skip(reply, "v");
            sd_bus_message_exit_container(reply);
        }
    }
    sd_bus_message_unref(reply);

    // Qt's 32 bit formats: 4 to 6 start with blue, 16 to 18 with red
    bool blue_first = format >= 4 && format <= 6, red_first = format >= 16 && format <= 18;
    bool ok = w && h && w < 32768 && h < 32768 && stride >= w * 4 && (blue_first || red_first);
    uint8_t *pixels = ok ? malloc((size_t)stride * h) : NULL;
    ok = pixels && read_all(fds[0], pixels, (size_t)stride * h) && save(path, pixels, w, h, stride, red_first ? 0 : 2, shot->most, out_w, out_h);
    free(pixels);
    close(fds[0]);
    return ok;
}

// Each can be several megabytes, and they are kept in memory
#define PICTURES 16

static void tidy(void)
{
    char path[320];
    for (unsigned i = 0; i < PICTURES; i++) {
        snprintf(path, sizeof path, "%s/%u.ppm", picture_dir, i);
        unlink(path);
    }
}

static void *picture_thread(void *unused)
{
    sd_bus *bus = NULL;
    unsigned count = 0;
    if (sd_bus_open_user(&bus) < 0)
        return NULL;
    sd_bus_set_method_call_timeout(bus, 2000000);
    for (;;) {
        pthread_mutex_lock(&shots_lock);
        while (!shots)
            pthread_cond_wait(&shots_wake, &shots_lock);
        struct shot *shot = shots;
        shots = shot->next;
        pthread_mutex_unlock(&shots_lock);

        // The dock may still be loading the last few, so names go round
        char path[320];
        snprintf(path, sizeof path, "%s/%u.ppm", picture_dir, count++ % PICTURES);
        uint32_t w = 0, h = 0;
        bool ok = has_graphics && take(bus, shot, path, &w, &h);

        pthread_mutex_lock(&printing);
        printf("{\"shot\":");
        print_string(shot->id);
        if (ok) {
            printf(",\"path\":");
            print_string(path);
            printf(",\"width\":%u,\"height\":%u", w, h);
        }
        putchar('}');
        end_line();
        pthread_mutex_unlock(&printing);
        free(shot);
    }
}

static void want_shot(const char *id, uint32_t most, bool screen)
{
    pthread_mutex_lock(&shots_lock);
    struct shot **at = &shots;
    for (; *at; at = &(*at)->next) {
        if ((*at)->screen == screen && !strcmp((*at)->id, id)) { // already waiting its turn
            pthread_mutex_unlock(&shots_lock);
            return;
        }
    }
    *at = must(calloc(1, sizeof **at));
    snprintf((*at)->id, MAX_ID, "%s", id);
    (*at)->most = most;
    (*at)->screen = screen;
    pthread_cond_signal(&shots_wake);
    pthread_mutex_unlock(&shots_lock);
}

// ---- The script inside KWin ----

static int on_screens(sd_bus_message *m, void *data, sd_bus_error *error)
{
    const char *json;
    if (sd_bus_message_read(m, "s", &json) >= 0 && json[0] == '{' && !strchr(json, '\n')) {
        pthread_mutex_lock(&printing);
        printf("%s", json);
        end_line();
        pthread_mutex_unlock(&printing);
    }
    return sd_bus_reply_method_return(m, NULL);
}

static const sd_bus_vtable bridge[] = {
    SD_BUS_VTABLE_START(0),
    SD_BUS_METHOD("Screens", "s", NULL, on_screens, SD_BUS_VTABLE_UNPRIVILEGED),
    SD_BUS_VTABLE_END,
};

static void load_script(sd_bus *bus, const char *source)
{
    const char *address, *mark;
    char path[320], object[64], text[8192];
    int number = -1;
    sd_bus_message *reply = NULL;

    FILE *in = fopen(source, "r");
    if (!in || sd_bus_get_unique_name(bus, &address) < 0) {
        fprintf(stderr, "lowdock-kwin: can't read %s\n", source);
        if (in)
            fclose(in);
        return;
    }
    text[fread(text, 1, sizeof text - 1, in)] = 0;
    fclose(in);
    snprintf(path, sizeof path, "%s/screens.js", picture_dir);
    FILE *out = fopen(path, "w");
    if (!out)
        return;
    if ((mark = strstr(strstr(text, "callDBus") ? strstr(text, "callDBus") : text, "@BUS@")))
        fprintf(out, "%.*s%s%s", (int)(mark - text), text, address, mark + 5);
    fclose(out);

    sd_bus_call_method(bus, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "unloadScript", NULL, NULL, "s", "lowdock");
    if (sd_bus_call_method(bus, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "loadScript", NULL, &reply, "ss", path, "lowdock") >= 0)
        sd_bus_message_read(reply, "i", &number);
    sd_bus_message_unref(reply);
    if (number < 0) {
        fprintf(stderr, "lowdock-kwin: KWin didn't take the script\n");
        return;
    }
    snprintf(object, sizeof object, "/Scripting/Script%d", number);
    sd_bus_call_method_async(bus, NULL, "org.kde.KWin", object, "org.kde.kwin.Script", "run", NULL, NULL, NULL);
}

// ---- Commands from the dock ----

static void command(char *line)
{
    char *save, *what = strtok_r(line, " \n", &save), *id = strtok_r(NULL, " \n", &save), *most = strtok_r(NULL, " \n", &save);
    if (!what || !id)
        return;
    if (!strcmp(what, "tidy")) {
        tidy();
        return;
    }
    if (!strcmp(what, "shot") || !strcmp(what, "screen")) {
        want_shot(id, most ? (uint32_t)strtoul(most, NULL, 10) : 0, what[1] == 'c');
        return;
    }
    for (struct window *w = windows; w; w = w->next) {
        if (strcmp(w->id, id))
            continue;
        if (!strcmp(what, "activate")) {
            org_kde_plasma_window_set_state(w->handle, STATE(MINIMIZED), 0);
            org_kde_plasma_window_set_state(w->handle, STATE(ACTIVE), STATE(ACTIVE));
        } else if (!strcmp(what, "minimize")) {
            org_kde_plasma_window_set_state(w->handle, STATE(MINIMIZED), STATE(MINIMIZED));
        } else if (!strcmp(what, "close")) {
            org_kde_plasma_window_close(w->handle);
        }
        return;
    }
}

int main(int argc, char **argv)
{
    const char *run = getenv("XDG_RUNTIME_DIR");
    snprintf(picture_dir, sizeof picture_dir, "%s/lowdock", run ? run : "/tmp");
    mkdir(picture_dir, 0700);
    struct stat st;
    if (lstat(picture_dir, &st) || !S_ISDIR(st.st_mode) || st.st_uid != getuid()) {
        fprintf(stderr, "lowdock-kwin: %s isn't ours\n", picture_dir);
        return 1;
    }

    struct wl_display *display = wl_display_connect(NULL);
    if (!display) {
        fprintf(stderr, "lowdock-kwin: no Wayland display\n");
        return 1;
    }
    struct wl_registry *registry = wl_display_get_registry(display);
    wl_registry_add_listener(registry, &registry_events, NULL);
    wl_display_roundtrip(display);
    if (!manager) {
        fprintf(stderr, "lowdock-kwin: KWin won't share its windows. Is lowdock-kwin.desktop installed, with this program's path in it?\n");
        return 2;
    }
    if (wl_proxy_get_version((struct wl_proxy *)manager) >= 17)
        ask_stack();

    sd_bus *bus = NULL;
    if (sd_bus_open_user(&bus) >= 0 && sd_bus_add_object_vtable(bus, NULL, "/lowdock", "org.lowdock.Bridge", bridge, NULL) >= 0) {
        sd_bus_set_method_call_timeout(bus, 3000000);
        load_script(bus, argc > 1 ? argv[1] : "/usr/lib/lowdock/lowdock-kwin.js");
    }
    pthread_t thread;
    pthread_create(&thread, NULL, picture_thread, NULL);

    wl_display_roundtrip(display);
    wl_display_roundtrip(display);
    changed = true;

    char input[1024];
    size_t have = 0;
    for (;;) {
        while (bus && sd_bus_process(bus, NULL) > 0) { }
        if (changed)
            report();
        while (wl_display_prepare_read(display))
            wl_display_dispatch_pending(display);
        if (changed) {
            wl_display_cancel_read(display);
            continue;
        }
        wl_display_flush(display);
        struct pollfd p[] = {
            { .fd = wl_display_get_fd(display), .events = POLLIN },
            { .fd = STDIN_FILENO, .events = POLLIN },
            { .fd = bus ? sd_bus_get_fd(bus) : -1, .events = (short)(bus ? sd_bus_get_events(bus) : 0) },
        };
        if (poll(p, 3, -1) < 0 && errno != EINTR) {
            wl_display_cancel_read(display);
            break;
        }
        if (p[0].revents & POLLIN)
            wl_display_read_events(display);
        else
            wl_display_cancel_read(display);
        if (wl_display_dispatch_pending(display) < 0 || p[0].revents & (POLLHUP | POLLERR))
            break; // KWin has gone
        if (p[1].revents) {
            ssize_t n = read(STDIN_FILENO, input + have, sizeof input - 1 - have);
            if (n <= 0)
                break; // the dock has gone
            have += (size_t)n;
            input[have] = 0;
            char *line = input, *end;
            while ((end = strchr(line, '\n'))) {
                *end = 0;
                command(line);
                line = end + 1;
            }
            have = strlen(line);
            if (have == sizeof input - 1)
                have = 0;
            memmove(input, line, have + 1);
        }
    }
    if (bus)
        sd_bus_call_method(bus, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "unloadScript", NULL, NULL, "s", "lowdock");
    sd_bus_flush_close_unref(bus);
    wl_display_disconnect(display);
    return 0;
}
