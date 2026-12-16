// SPDX-License-Identifier: Apache-2.0
// Modal so that a legacy proof cannot occupy the same GPU in parallel.
static GtkWidget *proof_dialog,*published,*plan,*report;
static GSubprocess *service;
static GDataInputStream *events;
static gchar *endpoint;
static void log_event(const char *msg){
    GtkTextBuffer *buf=gtk_text_view_get_buffer(GTK_TEXT_VIEW(report));
    GtkTextIter start,end;
    if(gtk_text_buffer_get_char_count(buf)>20000){
        gtk_text_buffer_get_start_iter(buf,&start);
        gtk_text_buffer_get_iter_at_offset(buf,&end,10000);
        gtk_text_buffer_delete(buf,&start,&end);
    }
    gtk_text_buffer_get_end_iter(buf,&end);
    gtk_text_buffer_insert(buf,&end,msg,-1);
    gtk_text_buffer_insert(buf,&end,"\n",1);
    gtk_text_view_scroll_to_iter(GTK_TEXT_VIEW(report),&end,0,FALSE,0,0);
}
static void node_read(GObject *source,GAsyncResult *res,gpointer unused){
    g_autofree gchar *row=g_data_input_stream_read_line_finish_utf8(G_DATA_INPUT_STREAM(source),res,NULL,NULL);
    if(!row){
        g_subprocess_wait(service,NULL,NULL);
        g_clear_object(&service);
        g_clear_object(&events);
        LABEL(published,T("Узел остановлен","Node stopped"));
        return;
    }
    gchar *msg=strchr(row,'\t');
    if(msg){
        *msg++=0;
        if(!strcmp(row,"serving")){
            LABEL(published,msg);
            const gchar *space=strrchr(msg,' ');
            g_free(endpoint);endpoint=g_strdup(space?space+1:msg);
        }
        if(!strcmp(row,"published")){
            g_autofree gchar *t=g_strdup_printf("%s   ·   %s",msg,endpoint?endpoint:"");
            LABEL(published,t);
        }
        if(!strcmp(row,"target"))LABEL(plan,msg);
        log_event(msg);
    }
    g_data_input_stream_read_line_async(events,G_PRIORITY_DEFAULT,NULL,node_read,NULL);
}
static void start_node(void){
    if(busy||querying||service)return;
    if(!trusted()){LABEL(status,T("Проверьте runtime","Check runtime"));return;}
    g_autofree gchar *dir=g_build_filename(output,"Node",NULL);
    if(g_mkdir_with_parents(dir,0700)){LABEL(status,T("Папка недоступна","Output directory unavailable"));return;}
    proof_dialog=gtk_dialog_new_with_buttons("GSZKR   /   Mainnet   /   0.4.4",GTK_WINDOW(win),GTK_DIALOG_MODAL,
        T("Открыть папку","Open folder"),1,T("Остановить","Stop"),GTK_RESPONSE_CLOSE,NULL);
    gtk_window_set_default_size(GTK_WINDOW(proof_dialog),650,440);
    GtkWidget *v=box(gtk_dialog_get_content_area(GTK_DIALOG(proof_dialog)),FALSE,12,NULL,TRUE);
    gtk_container_set_border_width(GTK_CONTAINER(v),20);
    label(v,T("Узел доказательств","Proof node"),"header",FALSE);
    label(v,T("M3 · Заголовки     M5 · Ядра     M5.1 · История ядер     M6 · Rangeproofs",
        "M3 · Headers     M5 · Kernels     M5.1 · Kernel history     M6 · Range proofs"),"dim",FALSE);
    published=label(v,T("Проверка комплекта…","Checking kit…"),"lime",FALSE);
    gtk_label_set_selectable(GTK_LABEL(published),TRUE);
    plan=label(v,"","dim",FALSE);
    GtkWidget *scroll=add(v,gtk_scrolled_window_new(NULL,NULL),NULL,TRUE);
    report=gtk_text_view_new();
    gtk_text_view_set_editable(GTK_TEXT_VIEW(report),FALSE);
    gtk_text_view_set_wrap_mode(GTK_TEXT_VIEW(report),GTK_WRAP_WORD_CHAR);
    gtk_container_add(GTK_CONTAINER(scroll),report);
    gboolean shared=gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(public_node));
    GtkWidget *help=label(v,shared?T("Все IPv4-интерфейсы. Укажите доступный IP и порт 19451. Адрес 0.0.0.0 нельзя использовать для подключения.",
        "All IPv4 interfaces. Peers need a reachable IP and port 19451. Do not enter 0.0.0.0 as a peer."):T("GSZKR 0.4.4 получает все четыре точки по v2. Для GrinSight доступен последний совместимый набор v1. Его высота указана в журнале. Закрытие окна остановит узел.",
        "GSZKR 0.4.4 receives all four points via v2. GrinSight receives the last compatible v1 set. See the log for its height. Closing this window stops the node."),"dim",FALSE);
    gtk_label_set_line_wrap(GTK_LABEL(help),TRUE);
    gtk_label_set_max_width_chars(GTK_LABEL(help),72);
    gtk_widget_show_all(proof_dialog);
    service=g_subprocess_new(G_SUBPROCESS_FLAGS_STDOUT_PIPE,NULL,driver,"--proof-node",dir,
        ACTIVE(device)==1?"cpu":"auto",ru?"gui-ru":"gui-en",shared?"0.0.0.0:19451":"lan",NULL);
    if(service){
        events=g_data_input_stream_new(g_subprocess_get_stdout_pipe(service));
        g_data_input_stream_read_line_async(events,G_PRIORITY_DEFAULT,NULL,node_read,NULL);
    }else LABEL(published,T("Ошибка запуска","Failed to start"));
    while(gtk_dialog_run(GTK_DIALOG(proof_dialog))==1){
        g_autofree gchar *uri=g_filename_to_uri(dir,NULL,NULL);
        if(uri)gtk_show_uri_on_window(GTK_WINDOW(proof_dialog),uri,GDK_CURRENT_TIME,NULL);
    }
    if(service)g_subprocess_send_signal(service,SIGTERM);
    gtk_widget_set_sensitive(proof_dialog,FALSE);
    while(service)g_main_context_iteration(NULL,TRUE);
    g_clear_pointer(&endpoint,g_free);
    gtk_widget_destroy(proof_dialog);
}
