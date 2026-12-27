/* UniBenchmark Linux — GTK4 原生界面
 * 构建: gcc main.c -o ub_linux $(pkg-config --cflags --libs gtk4) \
 *       -I../../core/include -L../../core/target/release -lub_core -Wl,-rpath,'$ORIGIN'
 * 统一 UBP-1.0 / UBS-1.0；事件经 g_idle_add 切主循环；不阻塞 UI。 */
#include <gtk/gtk.h>
#include <string.h>
#include <stdlib.h>
#include <stdio.h>
#include "ub_core.h"

/* ---------- 全局状态 ---------- */
static UbHandle* g_h = NULL;
static GtkWidget *g_window, *g_stack;
static GtkWidget *g_prog, *g_cur_label, *g_status_label, *g_live_list;
static GtkWidget *g_start_btn, *g_cancel_btn;
static GtkWidget *g_total_label, *g_module_list, *g_meta_label;
static GtkWidget *g_hist_list, *g_device_grid, *g_ai_list;
static GtkWidget *g_protocol_combo, *g_backend_combo, *g_threads_spin, *g_sust_spin;
static GtkWidget *g_cpu_chk, *g_mem_chk, *g_sto_chk, *g_ai_chk;
static guint64 g_run_id = 0;
static gboolean g_running = FALSE;
static char g_model_path[1024] = "";
static char g_last_result_json[1 << 20];
static int g_device_row = 0;

/* ---------- 工具 ---------- */
static void list_clear(GtkWidget* list) {
    GtkWidget* child;
    while ((child = gtk_widget_get_first_child(list))) gtk_list_box_remove(GTK_LIST_BOX(list), child);
}

static GtkWidget* make_row(const char* a, const char* b, const char* c) {
    GtkWidget* row = gtk_list_box_row_new();
    GtkWidget* box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
    gtk_widget_set_margin_start(box, 8); gtk_widget_set_margin_end(box, 8);
    gtk_widget_set_margin_top(box, 4); gtk_widget_set_margin_bottom(box, 4);
    GtkWidget* la = gtk_label_new(a); gtk_label_set_xalign(GTK_LABEL(la), 0);
    gtk_widget_set_size_request(la, 150, -1);
    GtkWidget* lb = gtk_label_new(b); gtk_label_set_xalign(GTK_LABEL(lb), 0);
    gtk_label_set_wrap(GTK_LABEL(lb), TRUE); gtk_widget_set_hexpand(lb, TRUE);
    GtkWidget* lc = gtk_label_new(c ? c : ""); gtk_label_set_xalign(GTK_LABEL(lc), 1);
    gtk_widget_set_size_request(lc, 90, -1);
    gtk_box_append(GTK_BOX(box), la); gtk_box_append(GTK_BOX(box), lb); gtk_box_append(GTK_BOX(box), lc);
    gtk_list_box_row_set_child(GTK_LIST_BOX_ROW(row), box);
    return row;
}

/* 极简 JSON 字段提取（仅用于展示层；完整数据以核心 JSON 为准） */
static int json_get_num(const char* j, const char* key, double* out) {
    char pat[128]; snprintf(pat, sizeof pat, "\"%s\":", key);
    const char* p = strstr(j, pat);
    if (!p) return 0;
    p += strlen(pat);
    while (*p == ' ') p++;
    if (*p == 'n') return 0; /* null */
    *out = strtod(p, NULL);
    return 1;
}
static int json_get_str(const char* j, const char* key, char* out, int cap) {
    char pat[128]; snprintf(pat, sizeof pat, "\"%s\":\"", key);
    const char* p = strstr(j, pat);
    if (!p) return 0;
    p += strlen(pat);
    int i = 0;
    while (*p && *p != '"' && i < cap - 1) out[i++] = *p++;
    out[i] = 0;
    return 1;
}

/* ---------- 事件（工作线程 → 主循环） ---------- */
typedef struct { char* json; } IdleEv;
static gboolean on_event_idle(gpointer data) {
    IdleEv* ev = data;
    const char* j = ev->json;
    char type[32]; json_get_str(j, "type", type, sizeof type);
    if (strcmp(type, "progress") == 0) {
        double p = 0; json_get_num(j, "progress", &p);
        gtk_progress_bar_set_fraction(GTK_PROGRESS_BAR(g_prog), p);
        char mod[64], test[128], buf[256];
        json_get_str(j, "module", mod, sizeof mod);
        json_get_str(j, "test", test, sizeof test);
        snprintf(buf, sizeof buf, "%s / %s  (%.0f%%)", mod, test, p * 100);
        gtk_label_set_text(GTK_LABEL(g_cur_label), buf);
    } else if (strcmp(type, "test_done") == 0) {
        char mod[64], test[128], unit[32], val[64], sc[32];
        double v = 0, s = 0;
        json_get_str(j, "module", mod, sizeof mod);
        json_get_str(j, "test", test, sizeof test);
        json_get_str(j, "unit", unit, sizeof unit);
        json_get_num(j, "value", &v);
        snprintf(val, sizeof val, "%.2f %s", v, unit);
        if (json_get_num(j, "score", &s)) snprintf(sc, sizeof sc, "%.0f", s); else strcpy(sc, "—");
        gtk_list_box_append(GTK_LIST_BOX(g_live_list), make_row(mod, test, sc));
        (void)val;
    } else if (strcmp(type, "run_done") == 0) {
        char status[64]; json_get_str(j, "status", status, sizeof status);
        g_running = FALSE;
        gtk_widget_set_sensitive(g_start_btn, TRUE);
        gtk_widget_set_sensitive(g_cancel_btn, FALSE);
        gtk_label_set_text(GTK_LABEL(g_status_label),
            strcmp(status, "completed") == 0 ? "测试完成" :
            strcmp(status, "cancelled") == 0 ? "已取消" : "完成（含错误）");
        char* out = NULL;
        if (ub_get_result(g_h, g_run_id, &out) == 0 && out) {
            g_strlcpy(g_last_result_json, out, sizeof g_last_result_json);
            ub_free_string(out);
        }
    }
    g_free(ev->json); g_free(ev);
    return G_SOURCE_REMOVE;
}
static void on_native_event(void* user, const char* json) {
    (void)user;
    IdleEv* ev = g_new0(IdleEv, 1);
    ev->json = g_strdup(json);
    g_idle_add(on_event_idle, ev);
}

/* ---------- 结果渲染 ---------- */
static void render_result(void) {
    if (!g_last_result_json[0]) return;
    const char* j = g_last_result_json;
    double total = 0;
    char label[64] = "总分（Legacy）";
    if (json_get_num(j, "overall_v1", &total)) strcpy(label, "Overall v1");
    else if (!json_get_num(j, "total", &total)) total = 0;
    char buf[128]; snprintf(buf, sizeof buf, "%s: %.1f", label, total);
    gtk_label_set_text(GTK_LABEL(g_total_label), buf);
    char proto[64], schema[64]; long algo = 0; double a = 0;
    json_get_str(j, "protocol_id", proto, sizeof proto);
    json_get_str(j, "score_schema_id", schema, sizeof schema);
    if (json_get_num(j, "algo_version", &a)) algo = (long)a;
    snprintf(buf, sizeof buf, "%s / %s · 算法 v%ld", proto, schema, algo);
    gtk_label_set_text(GTK_LABEL(g_meta_label), buf);
    list_clear(g_module_list);
    const char* p = j;
    while ((p = strstr(p, "\"id\":\""))) {
        p += 6;
        char id[64]; int i = 0;
        while (*p && *p != '"' && i < 63) id[i++] = *p++;
        id[i] = 0;
        if (*p) p++;
        const char* end = strstr(p, "\"id\":\"");
        char seg[8192];
        size_t n = end ? (size_t)(end - p) : strlen(p);
        if (n > sizeof seg - 1) n = sizeof seg - 1;
        memcpy(seg, p, n); seg[n] = 0;
        double sc = 0;
        char scs[32];
        if (json_get_num(seg, "score", &sc)) snprintf(scs, sizeof scs, "%.1f", sc); else strcpy(scs, "—");
        if (strcmp(id, "cpu") == 0 || strcmp(id, "memory") == 0 || strcmp(id, "storage") == 0 || strcmp(id, "ai") == 0)
            gtk_list_box_append(GTK_LIST_BOX(g_module_list), make_row(id, "模块分（加权几何平均）", scs));
        if (!end) break;
        p = end;
    }
}

/* ---------- 跑分控制 ---------- */
static void start_run(GtkButton* btn, gpointer user) {
    (void)btn; (void)user;
    if (g_running) return;
    char req[2048];
    int off = snprintf(req, sizeof req, "{\"modules\":[");
    int first = 1;
    if (gtk_check_button_get_active(GTK_CHECK_BUTTON(g_cpu_chk))) { off += snprintf(req+off, sizeof req-off, "%s\"cpu\"", first?"":","); first=0; }
    if (gtk_check_button_get_active(GTK_CHECK_BUTTON(g_mem_chk))) { off += snprintf(req+off, sizeof req-off, "%s\"memory\"", first?"":","); first=0; }
    if (gtk_check_button_get_active(GTK_CHECK_BUTTON(g_sto_chk))) { off += snprintf(req+off, sizeof req-off, "%s\"storage\"", first?"":","); first=0; }
    int ai = gtk_check_button_get_active(GTK_CHECK_BUTTON(g_ai_chk));
    if (ai) { off += snprintf(req+off, sizeof req-off, "%s\"ai\"", first?"":","); first=0; }
    off += snprintf(req+off, sizeof req-off, "]");
    if (gtk_combo_box_get_active(GTK_COMBO_BOX(g_protocol_combo)) == 0)
        off += snprintf(req+off, sizeof req-off, ",\"protocol\":\"UBP-1.0\"");
    if (ai) {
        if (!g_model_path[0]) { gtk_label_set_text(GTK_LABEL(g_status_label), "未找到模型文件"); return; }
        const char* backend = gtk_combo_box_get_active(GTK_COMBO_BOX(g_backend_combo)) == 0 ? "cpu" : "vulkan";
        off += snprintf(req+off, sizeof req-off,
            ",\"ai\":{\"model_path\":\"%s\",\"expected_sha256\":\"f84112155ccfadb50e9a2cd06efb4a91e4bca6e8f2062352fb186967864ca77c\","
            "\"backend\":\"%s\",\"threads\":%d,\"sustained_secs\":%d}",
            g_model_path, backend,
            (int)gtk_spin_button_get_value(GTK_SPIN_BUTTON(g_threads_spin)),
            (int)gtk_spin_button_get_value(GTK_SPIN_BUTTON(g_sust_spin)));
    }
    snprintf(req+off, sizeof req-off, "}");
    list_clear(g_live_list);
    g_last_result_json[0] = 0;
    guint64 id = 0;
    int rc = ub_start(g_h, req, &id);
    if (rc != 0) {
        char* e = NULL; ub_last_error(g_h, &e);
        char buf[512]; snprintf(buf, sizeof buf, "启动失败 rc=%d: %s", rc, e ? e : "?");
        gtk_label_set_text(GTK_LABEL(g_status_label), buf);
        if (e) ub_free_string(e);
        return;
    }
    g_run_id = id; g_running = TRUE;
    gtk_widget_set_sensitive(g_start_btn, FALSE);
    gtk_widget_set_sensitive(g_cancel_btn, TRUE);
    gtk_label_set_text(GTK_LABEL(g_status_label), "测试进行中");
}
static void cancel_run(GtkButton* btn, gpointer user) {
    (void)btn; (void)user;
    if (g_running) ub_cancel(g_h, g_run_id);
    gtk_label_set_text(GTK_LABEL(g_status_label), "取消中…");
}

/* ---------- 历史 ---------- */
static void load_history(void) {
    list_clear(g_hist_list);
    char* out = NULL;
    if (ub_list_history(g_h, 100, &out) != 0 || !out) return;
    const char* p = out;
    while ((p = strstr(p, "\"run_id\":"))) {
        double id = 0; json_get_num(p, "run_id", &id);
        char time[64] = "", status[32] = "", proto[32] = "legacy-0.1";
        json_get_str(p, "started_at", time, sizeof time);
        json_get_str(p, "status", status, sizeof status);
        json_get_str(p, "protocol_id", proto, sizeof proto);
        double sc = 0; char scs[32];
        if (json_get_num(p, "total_score", &sc)) snprintf(scs, sizeof scs, "%.0f", sc); else strcpy(scs, "—");
        char a[64], b[160];
        snprintf(a, sizeof a, "#%.0f", id);
        snprintf(b, sizeof b, "%s · %s · %s", time, proto, status);
        GtkWidget* row = make_row(a, b, scs);
        g_object_set_data(G_OBJECT(row), "run-id", GUINT_TO_POINTER((guint)id));
        gtk_list_box_append(GTK_LIST_BOX(g_hist_list), row);
        p += 8;
    }
    ub_free_string(out);
}
static void hist_selected(GtkListBox* box, GtkListBoxRow* row, gpointer user) {
    (void)box; (void)user;
    if (!row) return;
    guint id = GPOINTER_TO_UINT(g_object_get_data(G_OBJECT(row), "run-id"));
    char* out = NULL;
    if (ub_get_result(g_h, id, &out) == 0 && out) {
        g_strlcpy(g_last_result_json, out, sizeof g_last_result_json);
        ub_free_string(out);
        render_result();
        gtk_stack_set_visible_child_name(GTK_STACK(g_stack), "results");
    }
}

/* ---------- 设备 ---------- */
static void load_device(void) {
    char* out = NULL;
    if (ub_get_device_info(g_h, &out) != 0 || !out) return;
    static const char* keys[] = {"cpu_model","cpu_arch","cpu_cores_total","gpu_model","ram_bytes","storage_model","os","os_version","virtualization","translated","process_arch"};
    for (unsigned i = 0; i < G_N_ELEMENTS(keys); i++) {
        char val[256];
        if (!json_get_str(out, keys[i], val, sizeof val)) {
            double d = 0;
            if (json_get_num(out, keys[i], &d)) snprintf(val, sizeof val, "%.0f", d);
            else strcpy(val, "Unknown");
        }
        GtkWidget* l1 = gtk_label_new(keys[i]); gtk_label_set_xalign(GTK_LABEL(l1), 0);
        GtkWidget* l2 = gtk_label_new(val); gtk_label_set_xalign(GTK_LABEL(l2), 0);
        gtk_label_set_wrap(GTK_LABEL(l2), TRUE);
        gtk_grid_attach(GTK_GRID(g_device_grid), l1, 0, g_device_row, 1, 1);
        gtk_grid_attach(GTK_GRID(g_device_grid), l2, 1, g_device_row, 1, 1);
        g_device_row++;
    }
    ub_free_string(out);
}

/* ---------- 导出（GTK 4.6 兼容：GtkFileChooserNative） ---------- */
static void export_response(GtkNativeDialog* dlg, int response, gpointer user) {
    (void)user;
    if (response == GTK_RESPONSE_ACCEPT) {
        GFile* f = gtk_file_chooser_get_file(GTK_FILE_CHOOSER(dlg));
        if (f) {
            char* path = g_file_get_path(f);
            const char* fmt = strstr(path, ".html") ? "html" : "json";
            if (g_last_result_json[0]) {
                double id = 0; json_get_num(g_last_result_json, "run_id", &id);
                ub_export_report(g_h, (guint64)id, path, fmt);
            }
            g_free(path); g_object_unref(f);
        }
    }
    g_object_unref(dlg);
}
static void export_report(GtkButton* btn, gpointer user) {
    (void)btn;
    const char* ext = user;
    GtkFileChooserNative* dlg = gtk_file_chooser_native_new(
        "导出报告", GTK_WINDOW(g_window), GTK_FILE_CHOOSER_ACTION_SAVE, "_保存", "_取消");
    char name[128]; snprintf(name, sizeof name, "UniBenchmark-report.%s", ext);
    gtk_file_chooser_set_current_name(GTK_FILE_CHOOSER(dlg), name);
    g_signal_connect(dlg, "response", G_CALLBACK(export_response), NULL);
    gtk_native_dialog_show(GTK_NATIVE_DIALOG(dlg));
}

/* ---------- 页面构建 ---------- */
static GtkWidget* build_run_page(void) {
    GtkWidget* box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    gtk_widget_set_margin_start(box, 16); gtk_widget_set_margin_end(box, 16);
    gtk_widget_set_margin_top(box, 16); gtk_widget_set_margin_bottom(box, 16);
    GtkWidget* t = gtk_label_new("跑分"); gtk_label_set_xalign(GTK_LABEL(t), 0);
    PangoAttrList* attrs = pango_attr_list_new();
    pango_attr_list_insert(attrs, pango_attr_scale_new(1.6));
    pango_attr_list_insert(attrs, pango_attr_weight_new(PANGO_WEIGHT_BOLD));
    gtk_label_set_attributes(GTK_LABEL(t), attrs); pango_attr_list_unref(attrs);
    gtk_box_append(GTK_BOX(box), t);

    GtkWidget* prow = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    gtk_box_append(GTK_BOX(prow), gtk_label_new("协议"));
    g_protocol_combo = gtk_combo_box_text_new();
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(g_protocol_combo), "UBP-1.0");
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(g_protocol_combo), "Legacy 0.1");
    gtk_combo_box_set_active(GTK_COMBO_BOX(g_protocol_combo), 0);
    gtk_box_append(GTK_BOX(prow), g_protocol_combo);
    gtk_box_append(GTK_BOX(box), prow);

    GtkWidget* chk = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 16);
    g_cpu_chk = gtk_check_button_new_with_label("CPU");
    g_mem_chk = gtk_check_button_new_with_label("内存");
    g_sto_chk = gtk_check_button_new_with_label("存储");
    g_ai_chk = gtk_check_button_new_with_label("AI");
    gtk_check_button_set_active(GTK_CHECK_BUTTON(g_cpu_chk), TRUE);
    gtk_check_button_set_active(GTK_CHECK_BUTTON(g_mem_chk), TRUE);
    gtk_check_button_set_active(GTK_CHECK_BUTTON(g_sto_chk), TRUE);
    gtk_check_button_set_active(GTK_CHECK_BUTTON(g_ai_chk), TRUE);
    gtk_box_append(GTK_BOX(chk), g_cpu_chk); gtk_box_append(GTK_BOX(chk), g_mem_chk);
    gtk_box_append(GTK_BOX(chk), g_sto_chk); gtk_box_append(GTK_BOX(chk), g_ai_chk);
    gtk_box_append(GTK_BOX(box), chk);

    GtkWidget* airow = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    gtk_box_append(GTK_BOX(airow), gtk_label_new("AI 后端"));
    g_backend_combo = gtk_combo_box_text_new();
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(g_backend_combo), "CPU");
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(g_backend_combo), "Vulkan");
    gtk_combo_box_set_active(GTK_COMBO_BOX(g_backend_combo), 0);
    gtk_box_append(GTK_BOX(airow), g_backend_combo);
    gtk_box_append(GTK_BOX(airow), gtk_label_new("线程"));
    g_threads_spin = gtk_spin_button_new_with_range(1, 64, 1);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(g_threads_spin), 4);
    gtk_box_append(GTK_BOX(airow), g_threads_spin);
    gtk_box_append(GTK_BOX(airow), gtk_label_new("持续(s)"));
    g_sust_spin = gtk_spin_button_new_with_range(10, 600, 10);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(g_sust_spin), 60);
    gtk_box_append(GTK_BOX(airow), g_sust_spin);
    gtk_box_append(GTK_BOX(box), airow);

    GtkWidget* btns = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    g_start_btn = gtk_button_new_with_label("开始测试");
    g_cancel_btn = gtk_button_new_with_label("取消");
    gtk_widget_set_sensitive(g_cancel_btn, FALSE);
    g_signal_connect(g_start_btn, "clicked", G_CALLBACK(start_run), NULL);
    g_signal_connect(g_cancel_btn, "clicked", G_CALLBACK(cancel_run), NULL);
    g_status_label = gtk_label_new("就绪");
    gtk_box_append(GTK_BOX(btns), g_start_btn); gtk_box_append(GTK_BOX(btns), g_cancel_btn);
    gtk_box_append(GTK_BOX(btns), g_status_label);
    gtk_box_append(GTK_BOX(box), btns);

    g_prog = gtk_progress_bar_new();
    gtk_box_append(GTK_BOX(box), g_prog);
    g_cur_label = gtk_label_new(""); gtk_label_set_xalign(GTK_LABEL(g_cur_label), 0);
    gtk_box_append(GTK_BOX(box), g_cur_label);

    GtkWidget* scroller = gtk_scrolled_window_new();
    gtk_widget_set_vexpand(scroller, TRUE);
    g_live_list = gtk_list_box_new();
    gtk_list_box_set_selection_mode(GTK_LIST_BOX(g_live_list), GTK_SELECTION_NONE);
    gtk_scrolled_window_set_child(GTK_SCROLLED_WINDOW(scroller), g_live_list);
    gtk_box_append(GTK_BOX(box), scroller);
    return box;
}

static GtkWidget* build_results_page(void) {
    GtkWidget* box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    gtk_widget_set_margin_start(box, 16); gtk_widget_set_margin_end(box, 16);
    gtk_widget_set_margin_top(box, 16);
    g_total_label = gtk_label_new("暂无结果"); gtk_label_set_xalign(GTK_LABEL(g_total_label), 0);
    gtk_box_append(GTK_BOX(box), g_total_label);
    g_meta_label = gtk_label_new(""); gtk_label_set_xalign(GTK_LABEL(g_meta_label), 0);
    gtk_box_append(GTK_BOX(box), g_meta_label);
    GtkWidget* exp = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    GtkWidget* bj = gtk_button_new_with_label("导出 JSON");
    GtkWidget* bh = gtk_button_new_with_label("导出 HTML");
    g_signal_connect(bj, "clicked", G_CALLBACK(export_report), (gpointer)"json");
    g_signal_connect(bh, "clicked", G_CALLBACK(export_report), (gpointer)"html");
    gtk_box_append(GTK_BOX(exp), bj); gtk_box_append(GTK_BOX(exp), bh);
    gtk_box_append(GTK_BOX(box), exp);
    GtkWidget* scroller = gtk_scrolled_window_new();
    gtk_widget_set_vexpand(scroller, TRUE);
    g_module_list = gtk_list_box_new();
    gtk_list_box_set_selection_mode(GTK_LIST_BOX(g_module_list), GTK_SELECTION_NONE);
    gtk_scrolled_window_set_child(GTK_SCROLLED_WINDOW(scroller), g_module_list);
    gtk_box_append(GTK_BOX(box), scroller);
    return box;
}

static GtkWidget* build_simple_list_page(const char* title, GtkWidget** list_out, GCallback sel) {
    GtkWidget* box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    gtk_widget_set_margin_start(box, 16); gtk_widget_set_margin_end(box, 16);
    gtk_widget_set_margin_top(box, 16);
    GtkWidget* t = gtk_label_new(title); gtk_label_set_xalign(GTK_LABEL(t), 0);
    gtk_box_append(GTK_BOX(box), t);
    GtkWidget* scroller = gtk_scrolled_window_new();
    gtk_widget_set_vexpand(scroller, TRUE);
    *list_out = gtk_list_box_new();
    if (sel) g_signal_connect(*list_out, "row-selected", sel, NULL);
    gtk_scrolled_window_set_child(GTK_SCROLLED_WINDOW(scroller), *list_out);
    gtk_box_append(GTK_BOX(box), scroller);
    return box;
}

static void activate(GtkApplication* app, gpointer user) {
    (void)user;
    g_window = gtk_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(g_window), "UniBenchmark");
    gtk_window_set_icon_name(GTK_WINDOW(g_window), "com.localai.unibenchmark");
    gtk_window_set_default_size(GTK_WINDOW(g_window), 960, 680);

    GtkWidget* hbox = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
    g_stack = gtk_stack_new();
    gtk_stack_set_transition_type(GTK_STACK(g_stack), GTK_STACK_TRANSITION_TYPE_CROSSFADE);
    GtkWidget* sidebar = gtk_stack_sidebar_new();
    gtk_stack_sidebar_set_stack(GTK_STACK_SIDEBAR(sidebar), GTK_STACK(g_stack));

    GtkWidget* home = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
    gtk_widget_set_margin_start(home, 24); gtk_widget_set_margin_top(home, 24);
    GtkWidget* ht = gtk_label_new("UniBenchmark"); gtk_label_set_xalign(GTK_LABEL(ht), 0);
    PangoAttrList* a = pango_attr_list_new();
    pango_attr_list_insert(a, pango_attr_scale_new(2.0));
    pango_attr_list_insert(a, pango_attr_weight_new(PANGO_WEIGHT_BOLD));
    gtk_label_set_attributes(GTK_LABEL(ht), a); pango_attr_list_unref(a);
    gtk_box_append(GTK_BOX(home), ht);
    gtk_box_append(GTK_BOX(home), gtk_label_new("统一基准协议 UBP-1.0 · 评分体系 UBS-1.0 · 参考设备 Apple M4"));
    gtk_box_append(GTK_BOX(home), gtk_label_new("GTK4 原生界面 · Rust 核心 · 真实计算 · 原始数据完整保留"));
    gtk_stack_add_titled(GTK_STACK(g_stack), home, "home", "首页");

    g_device_grid = gtk_grid_new();
    gtk_grid_set_column_spacing(GTK_GRID(g_device_grid), 24);
    gtk_grid_set_row_spacing(GTK_GRID(g_device_grid), 6);
    gtk_widget_set_margin_start(g_device_grid, 16); gtk_widget_set_margin_top(g_device_grid, 16);
    GtkWidget* dev_scroller = gtk_scrolled_window_new();
    gtk_scrolled_window_set_child(GTK_SCROLLED_WINDOW(dev_scroller), g_device_grid);
    gtk_stack_add_titled(GTK_STACK(g_stack), dev_scroller, "device", "设备信息");

    gtk_stack_add_titled(GTK_STACK(g_stack), build_run_page(), "run", "跑分");
    gtk_stack_add_titled(GTK_STACK(g_stack), build_results_page(), "results", "结果");
    gtk_stack_add_titled(GTK_STACK(g_stack), build_simple_list_page("历史记录（点击查看）", &g_hist_list, G_CALLBACK(hist_selected)), "history", "历史");
    gtk_stack_add_titled(GTK_STACK(g_stack), build_simple_list_page("AI Benchmark 详情（完成跑分后查看结果页）", &g_ai_list, NULL), "ai", "AI 详情");

    GtkWidget* settings = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    gtk_widget_set_margin_start(settings, 16); gtk_widget_set_margin_top(settings, 16);
    char buf[1200];
    snprintf(buf, sizeof buf, "模型：%s", g_model_path[0] ? g_model_path : "未找到（设置 UB_MODEL 环境变量）");
    gtk_box_append(GTK_BOX(settings), gtk_label_new(buf));
    snprintf(buf, sizeof buf, "核心版本：%s · ABI %u", ub_core_version(), ub_abi_version());
    gtk_box_append(GTK_BOX(settings), gtk_label_new(buf));
    gtk_box_append(GTK_BOX(settings), gtk_label_new("排行榜预留：统一 JSON 报告，未来接入需用户主动授权。"));
    gtk_stack_add_titled(GTK_STACK(g_stack), settings, "settings", "设置");

    gtk_box_append(GTK_BOX(hbox), sidebar);
    gtk_widget_set_hexpand(g_stack, TRUE);
    gtk_box_append(GTK_BOX(hbox), g_stack);
    gtk_window_set_child(GTK_WINDOW(g_window), hbox);

    load_device();
    load_history();
    gtk_window_present(GTK_WINDOW(g_window));
}

int main(int argc, char** argv) {
    const char* env = getenv("UB_MODEL");
    if (env) g_strlcpy(g_model_path, env, sizeof g_model_path);
    else {
        const char* cands[] = {
            "Assets/localai-pro-birthday-q4_k_m.gguf",
            "localai-pro-birthday-q4_k_m.gguf",
            "../../assets/models/localai-pro-birthday-q4_k_m.gguf",
        };
        for (unsigned i = 0; i < G_N_ELEMENTS(cands); i++)
            if (g_file_test(cands[i], G_FILE_TEST_EXISTS)) { g_strlcpy(g_model_path, cands[i], sizeof g_model_path); break; }
    }
    char db[1024];
    snprintf(db, sizeof db, "%s/UniBenchmark/history.db", g_get_user_data_dir());
    char dir[1024]; snprintf(dir, sizeof dir, "%s/UniBenchmark", g_get_user_data_dir());
    g_mkdir_with_parents(dir, 0755);
    g_h = ub_create(db);
    if (!g_h) { fprintf(stderr, "ub_create failed\n"); return 1; }
    if (ub_abi_version() != 1) { fprintf(stderr, "ABI mismatch\n"); return 1; }
    ub_set_event_callback(g_h, on_native_event, NULL);

    GtkApplication* app = gtk_application_new("com.localai.unibenchmark", G_APPLICATION_FLAGS_NONE);
    g_signal_connect(app, "activate", G_CALLBACK(activate), NULL);
    int status = g_application_run(G_APPLICATION(app), argc, argv);
    g_object_unref(app);
    ub_destroy(g_h);
    return status;
}