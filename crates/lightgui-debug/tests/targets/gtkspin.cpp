// Debugger test target: GTK app that sits in gtk_main() forever
// (no quit timer, no auto-click) — the Stop/interrupt probe target.
// The C guide's bug 4 is "Stop times out on a GUI app stuck in
// gtk_main"; this target reproduces that state on demand.
// Compile with: g++ -g -O0 -o gtkspin gtkspin.cpp $(pkg-config --cflags --libs gtk+-3.0)
#include <gtk/gtk.h>
#include <cstdio>

static int counter = 0;
static GtkWidget* label = nullptr;

static void on_clicked(GtkButton*, gpointer) {
    counter++;
    char buf[64];
    std::snprintf(buf, sizeof buf, "Clicks: %d", counter);
    gtk_label_set_text(GTK_LABEL(label), buf);
}

int main(int argc, char** argv) {
    gtk_init(&argc, &argv);
    GtkWidget* win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_title(GTK_WINDOW(win), "Debugger GTK Spin Test");
    gtk_window_set_default_size(GTK_WINDOW(win), 300, 120);
    g_signal_connect(win, "destroy", G_CALLBACK(gtk_main_quit), nullptr);
    GtkWidget* box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
    gtk_container_add(GTK_CONTAINER(win), box);
    label = gtk_label_new("Clicks: 0");
    gtk_box_pack_start(GTK_BOX(box), label, TRUE, TRUE, 0);
    GtkWidget* button = gtk_button_new_with_label("Click me");
    g_signal_connect(button, "clicked", G_CALLBACK(on_clicked), nullptr);
    gtk_box_pack_start(GTK_BOX(box), button, TRUE, TRUE, 0);
    gtk_widget_show_all(win);
    // No quit timer: this app sits in gtk_main() until killed.
    gtk_main();
    std::printf("CLICKS=%d\n", counter);
    std::fflush(stdout);
    return 0;
}
