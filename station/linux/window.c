// SPDX-License-Identifier: Apache-2.0
// Window of the point station. The station runs as a service of the user, this
// window only shows its state and changes its settings, so it can be closed.
#include <gtk/gtk.h>
#include <glib/gstdio.h>
#include <locale.h>
#include <string.h>
#include <arpa/inet.h>
#include <ifaddrs.h>
#include <net/if.h>
#include <netinet/in.h>

#define SERVICE "gszkr-station.service"
#define T(r,e) (ru?(r):(e))
static gboolean ru,filling,running,asking,first_point;
static gchar *worker,*dir;
static GHashTable *now;
static GtkWidget *win,*lang,*title,*state,*detail,*cap[3],*val[3],*card,*card_note,*serve_caption,*listen_box,*device_box,*hours_box,*at_login,*go,*try_card,*logs,*pick,*list_caption,*list,*address,*serve_name,*device_name,*hours_name,*pulse;
static GPtrArray *rows;

static const gchar *get(const gchar *k){const gchar *v=now?g_hash_table_lookup(now,k):NULL;return v?v:"";}
static guint64 number(const gchar *k){return g_ascii_strtoull(get(k),NULL,10);}
static gchar *grouped(guint64 n){
    if(!n)return g_strdup("—");
    g_autofree gchar *d=g_strdup_printf("%" G_GUINT64_FORMAT,n);GString *s=g_string_new(NULL);size_t len=strlen(d);
    for(size_t i=0;i<len;i++){if(i&&(len-i)%3==0)g_string_append(s,"\u202f");g_string_append_c(s,d[i]);}
    return g_string_free(s,FALSE);
}
static gchar *span(gint64 sec){
    if(sec<0)sec=0;
    gint64 h=sec/3600,m=sec/60%60;
    if(h>=48)return g_strdup_printf(T("%d сут %d ч","%d d %d h"),(int)(h/24),(int)(h%24));
    if(h)return g_strdup_printf(T("%d ч %02d мин","%d h %02d min"),(int)h,(int)m);
    return g_strdup_printf(T("%d мин","%d min"),(int)m);
}
static void text(GtkWidget *w,const gchar *s){if(strcmp(gtk_label_get_text(GTK_LABEL(w)),s))gtk_label_set_text(GTK_LABEL(w),s);}
static void message(const gchar *head,const gchar *body){
    GtkWidget *d=gtk_message_dialog_new(GTK_WINDOW(win),GTK_DIALOG_MODAL,GTK_MESSAGE_INFO,GTK_BUTTONS_CLOSE,"%s",head);
    if(body&&*body)gtk_message_dialog_format_secondary_text(GTK_MESSAGE_DIALOG(d),"%s",body);
    gtk_dialog_run(GTK_DIALOG(d));gtk_widget_destroy(d);
}
/* Runs a program to its end. For the short ones only. */
static gboolean call(gchar **out,const gchar *const *argv){
    g_autoptr(GError) e=NULL;g_autoptr(GSubprocess) p=g_subprocess_newv(argv,G_SUBPROCESS_FLAGS_STDOUT_PIPE|G_SUBPROCESS_FLAGS_STDERR_MERGE,&e);
    if(!p){if(out)*out=g_strdup(e->message);return FALSE;}
    g_autofree gchar *o=NULL;gboolean ok=g_subprocess_communicate_utf8(p,NULL,NULL,&o,NULL,NULL)&&g_subprocess_get_successful(p);
    if(out)*out=g_steal_pointer(&o);
    return ok;
}
static gboolean service(const gchar *verb,gchar **out){const gchar *a[]={"systemctl","--user",verb,SERVICE,NULL};return call(out,a);}

/* --- drawing --- */
/* no_show_all keeps the label of a button hidden as well */
static void fill(GtkWidget *w,const gchar *const *names,const gchar *id){
    int n=gtk_combo_box_get_active(GTK_COMBO_BOX(w));
    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(w));
    for(int i=0;names[i];i+=2)gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(w),names[i],names[i+1]);
    if(id){
        if(!gtk_combo_box_set_active_id(GTK_COMBO_BOX(w),id)){
            gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(w),id,id);gtk_combo_box_set_active_id(GTK_COMBO_BOX(w),id);
        }
    }else gtk_combo_box_set_active(GTK_COMBO_BOX(w),n);
}
static const gchar *or(const gchar *v,const gchar *d){return *v?v:d;}
static void choices(void){
    filling=TRUE;
    const gchar *l[]={"local",T("Только этот компьютер","This computer only"),"lan",T("Домашняя сеть","Home network"),"internet",T("Интернет","Internet"),NULL};
    const gchar *d[]={"auto",T("Выбрать автоматически","Choose automatically"),"cuda",T("Видеокарта NVIDIA","NVIDIA card"),"cpu",T("Процессор, для проверки","Processor, for tests"),NULL};
    const gchar *h[]={"",T("В любое время","At any time"),"23-7",T("Ночью, с 23 до 7","At night, 23 to 7"),"9-18",T("Днём, с 9 до 18","In the day, 9 to 18"),NULL};
    fill(listen_box,l,or(get("listen"),"local"));fill(device_box,d,or(get("prove"),"auto"));fill(hours_box,h,get("hours"));
    filling=FALSE;
}
static gchar *home_address(void){
    struct ifaddrs *all=NULL;gchar *found=NULL;
    if(getifaddrs(&all))return NULL;
    for(struct ifaddrs *a=all;a&&!found;a=a->ifa_next){
        if(!a->ifa_addr||a->ifa_addr->sa_family!=AF_INET||(a->ifa_flags&IFF_LOOPBACK)||!(a->ifa_flags&IFF_UP))continue;
        char b[INET_ADDRSTRLEN];
        if(inet_ntop(AF_INET,&((struct sockaddr_in*)(void*)a->ifa_addr)->sin_addr,b,sizeof b))found=g_strdup(b);
    }
    freeifaddrs(all);return found;
}
static void draw(void){
    const gchar *s=get("state");gint64 t=g_get_real_time()/G_USEC_PER_SEC;
    gboolean none=!strcmp(get("on_device"),"none"),proving=running&&!strcmp(s,"proving"),failed=running&&!strcmp(s,"failed");
    g_autofree gchar *height=grouped(number("height"));g_autofree gchar *more=NULL;const gchar *head;
    if(*get("settings_error")){head=T("Ошибка в настройках","The settings have an error");more=g_strdup(get("settings_error"));}
    else if(!first_point){head=T("Нужна первая точка","A first point is needed");more=g_strdup(T("Выберите папку с первой точкой. Дальше станция продлевает её сама.","Choose the folder with the first point. The station extends it from there."));}
    else if(!running){head=T("Остановлена","Stopped");more=g_strdup(T("Точка не раздаётся и не продлевается.","The point is neither served nor extended."));}
    else if(!*s){head=T("Запускается…","Starting…");more=g_strdup(T("Проверяет точку и видеокарту.","Checks the point and the card."));}
    else if(proving){
        g_autofree gchar *g=grouped(number("goal")),*d=span(t-(gint64)number("written"));
        head=T("Продлевает точку","Extends the point");more=g_strdup_printf(T("До блока %s, идёт %s. Прежняя точка раздаётся.","To block %s, for %s. The point before it is served."),g,d);
    }else if(failed){
        head=T("Продлить не удалось, повторит сама","Could not extend, will try again");more=g_strdup(get("error"));
    }else if(none){head=T("Раздаёт точку, не продлевает","Serves the point, does not extend it");more=g_strdup(T("Подходящая видеокарта NVIDIA не найдена.","No usable NVIDIA card was found."));}
    else{head=T("Работает","Running");more=g_strdup(T("Точка раздаётся. Новые блоки загружаются заранее.","The point is served. New blocks are fetched in advance."));}
    text(state,head);text(detail,more);
    gtk_widget_set_name(state,failed||none||*get("settings_error")?"warn":running&&*s?"good":"plain");
    gtk_widget_set_visible(pulse,proving);if(proving)gtk_progress_bar_pulse(GTK_PROGRESS_BAR(pulse));
    text(cap[0],T("Блок точки","Block of the point"));text(cap[1],T("Возраст","Age"));text(cap[2],T("Следующее продление","Next extension"));
    text(val[0],height);
    g_autofree gchar *age=number("block_time")?span(t-(gint64)number("block_time")):g_strdup("—");text(val[1],age);
    /* a block a minute, and the point stays an hour behind the tip */
    g_autofree gchar *left=NULL;
    if(proving)left=g_strdup(T("идёт","now"));
    else if(!running||none||!number("next"))left=g_strdup("—");
    else{gint64 due=(gint64)number("block_time")+((gint64)number("next")-(gint64)number("height")+60)*60-t;g_autofree gchar *x=span(due);left=due<600?g_strdup(T("скоро","soon")):g_strdup_printf(T("через %s","in %s"),x);}
    text(val[2],left);
    g_autofree gchar *what=NULL;
    if(!*get("on_device"))what=g_strdup(T("Видеокарта ещё не проверена","The card has not been checked yet"));
    else if(none)what=g_strdup(T("Видеокарта: не найдена","Card: none"));
    else if(!strcmp(get("on_device"),"cpu"))what=g_strdup(T("Считает на процессоре","Proves on the processor"));
    else what=g_strdup_printf("%s   ·   RISC Zero %s",or(get("on_card"),"Apple Metal"),or(get("on_risc0"),"?"));
    text(card,what);
    g_autofree gchar *note=NULL;
    if(none)note=g_strdup_printf("%s%s%s",strcmp(get("on_reason"),"nvidia-smi names no card")?get("on_reason"):"",strcmp(get("on_reason"),"nvidia-smi names no card")?"\n":"",T("На процессоре скорее возможны только тесты: обычному нужно 2–3 суток на одни сутки блоков. Очень мощному можно дать работу в списке ниже.","A processor is realistic only for tests: an ordinary one needs 2 to 3 days for one day of blocks. A very powerful one can be chosen below."));
    else if(!strcmp(get("on_device"),"cpu"))note=g_strdup(T("Режим для проверки. Обычный процессор будет отставать от цепи.","This is for tests. An ordinary processor falls behind the chain."));
    else if(*get("on_program"))note=g_strdup_printf(T("Программа %s, сегмент 2^%s","Prover %s, segment 2^%s"),get("on_program"),get("on_segment"));
    text(card_note,note?note:"");gtk_widget_set_visible(card_note,note!=NULL);
    g_autofree gchar *where=NULL;const gchar *l=or(get("listen"),"local"),*port=strrchr(get("address"),':');
    if(running&&port&&!strcmp(l,"lan")){g_autofree gchar *ip=home_address();where=g_strdup_printf(T("Адрес в домашней сети: %s%s","Address in the home network: %s%s"),ip?ip:"?",port);}
    else if(running&&port&&!strcmp(l,"internet"))where=g_strdup_printf(T("Порт TCP %s. На маршрутизаторе его нужно открыть самому.","Port TCP %s. You have to open it on the router yourself."),port+1);
    else if(running&&port)where=g_strdup_printf(T("Адрес: %s","Address: %s"),get("address"));
    text(address,where?where:"");gtk_widget_set_visible(address,where!=NULL);
    gtk_button_set_label(GTK_BUTTON(go),running?T("Остановить","Stop"):T("Запустить","Start"));
    gtk_widget_set_name(go,running?"stop":"go");gtk_widget_set_visible(go,first_point||running);gtk_widget_set_visible(pick,!first_point&&!running);gtk_widget_set_sensitive(pick,!asking);
    gtk_widget_set_sensitive(try_card,!asking&&!proving);
    gtk_button_set_label(GTK_BUTTON(try_card),asking?T("Проверяется…","Checking…"):T("Проверить видеокарту","Check the card"));
    GList *old=gtk_container_get_children(GTK_CONTAINER(list));for(GList *i=old;i;i=i->next)gtk_widget_destroy(i->data);g_list_free(old);
    gtk_widget_set_visible(list_caption,rows->len>0);gtk_widget_set_visible(list,rows->len>0);
    for(guint i=0;i<rows->len;i++){
        gchar **c=g_ptr_array_index(rows,i);if(g_strv_length(c)<8)continue;
        gboolean ok=!strcmp(c[4],"ok");g_autofree gchar *to=grouped(g_ascii_strtoull(c[3],NULL,10));
        g_autofree gchar *blocks=g_strdup_printf("+%" G_GUINT64_FORMAT,g_ascii_strtoull(c[3],NULL,10)-g_ascii_strtoull(c[2],NULL,10));
        g_autofree gchar *took=g_strdup_printf(T("%s мин","%s min"),c[5]);
        if(ru)for(gchar *p=took;*p;p++)if(*p=='.')*p=',';
        const gchar *cells[]={c[1],to,blocks,took,ok?c[6]:c[7]};
        for(int k=0;k<5;k++){
            GtkWidget *x=gtk_label_new(cells[k]);gtk_label_set_xalign(GTK_LABEL(x),k>0&&k<4?1:0);gtk_widget_set_name(x,ok?"dim":"warn-small");
            if(k==4){gtk_label_set_ellipsize(GTK_LABEL(x),PANGO_ELLIPSIZE_END);gtk_widget_set_hexpand(x,TRUE);gtk_widget_set_tooltip_text(x,cells[k]);}
            gtk_grid_attach(GTK_GRID(list),x,k,(int)i,1,1);
        }
    }
    gtk_widget_show_all(list);gtk_widget_set_visible(list,rows->len>0);
}
static void names(void){
    gtk_widget_show(gtk_bin_get_child(GTK_BIN(go)));gtk_widget_show(gtk_bin_get_child(GTK_BIN(pick)));
    text(title,T("Станция точки","Point station"));gtk_button_set_label(GTK_BUTTON(lang),ru?"English":"Русский");
    text(serve_name,T("Кому раздавать","Serve to"));text(device_name,T("На чём считать","Prove on"));text(hours_name,T("Когда считать","Prove when"));
    gtk_button_set_label(GTK_BUTTON(at_login),T("Запускать при входе в систему","Start at sign-in"));
    gtk_button_set_label(GTK_BUTTON(logs),T("Журналы","Logs"));gtk_button_set_label(GTK_BUTTON(pick),T("Выбрать первую точку…","Choose the first point…"));
    text(list_caption,T("Последние продления","Last extensions"));text(serve_caption,T("Настройки","Settings"));
    choices();draw();
}

/* --- state --- */
static void take(const gchar *out){
    if(now)g_hash_table_destroy(now);
    now=g_hash_table_new_full(g_str_hash,g_str_equal,g_free,g_free);g_ptr_array_set_size(rows,0);
    gchar **all=g_strsplit(out,"\n",-1);
    for(int i=0;all[i];i++){
        if(g_str_has_prefix(all[i],"row\t")){g_ptr_array_add(rows,g_strsplit(all[i],"\t",-1));continue;}
        gchar *tab=strchr(all[i],'\t');if(!tab)continue;
        g_hash_table_insert(now,g_strndup(all[i],tab-all[i]),g_strdup(tab+1));
    }
    g_strfreev(all);first_point=!strcmp(get("start"),"1");
}
static void refresh(void){
    g_autofree gchar *out=NULL;const gchar *a[]={worker,"--node","status",dir,NULL};
    running=service("is-active",NULL);
    if(call(&out,a))take(out);else{take("");}
    draw();
}
static gboolean tick(gpointer p){refresh();return G_SOURCE_CONTINUE;}
static gboolean change(const gchar *k,const gchar *v){
    g_autofree gchar *pair=g_strdup_printf("%s=%s",k,v),*out=NULL;const gchar *a[]={worker,"--node","settings",dir,pair,NULL};
    if(!call(&out,a)){message(T("Настройка не сохранена","The setting was not saved"),out);return FALSE;}
    return TRUE;
}
static gboolean sure(const gchar *head,const gchar *body){
    GtkWidget *d=gtk_message_dialog_new(GTK_WINDOW(win),GTK_DIALOG_MODAL,GTK_MESSAGE_QUESTION,GTK_BUTTONS_YES_NO,"%s",head);
    gtk_message_dialog_format_secondary_text(GTK_MESSAGE_DIALOG(d),"%s",body);gtk_dialog_set_default_response(GTK_DIALOG(d),GTK_RESPONSE_NO);
    gboolean y=gtk_dialog_run(GTK_DIALOG(d))==GTK_RESPONSE_YES;gtk_widget_destroy(d);return y;
}
static void on_choice(GtkComboBox *box,gpointer key){
    const gchar *id=gtk_combo_box_get_active_id(box);if(filling||!id)return;
    if(!strcmp(key,"listen")&&!strcmp(id,"internet")&&!sure(T("Раздавать точку всем в интернете?","Serve the point to everybody on the internet?"),
        T("Ваш адрес увидит каждый, кто подключится. Ключей и монет на станции нет. За сутки уйдёт не больше 5 ГБ.","Everybody who connects sees your address. There are no keys and no coins on the station. At most 5 GB go out in a day."))){choices();return;}
    gboolean ok=change(key,id);
    if(ok&&running){
        if(!strcmp(get("state"),"proving")&&!sure(T("Перезапустить станцию сейчас?","Restart the station now?"),T("Идёт расчёт. Готовые части сохранятся, начатая посчитается заново. Без перезапуска настройка подействует в следующий раз.","A proof is running. Finished parts are kept, the current one begins again. Without a restart the setting takes effect next time."))){refresh();choices();return;}
        gchar *out=NULL;if(!service("restart",&out))message(T("Станция не перезапустилась","The station did not restart"),out);
        g_free(out);
    }
    refresh();choices();
}
static void on_go(GtkButton *b,gpointer p){
    gchar *out=NULL;if(!service(running?"stop":"start",&out))message(T("Не получилось","That did not work"),out);
    g_free(out);refresh();
}
static void on_login(GtkToggleButton *b,gpointer p){
    if(filling)return;
    gchar *out=NULL;if(!service(gtk_toggle_button_get_active(b)?"enable":"disable",&out))message(T("Автозапуск не изменён","Start at sign-in was not changed"),out);
    g_free(out);filling=TRUE;gtk_toggle_button_set_active(b,service("is-enabled",NULL));filling=FALSE;
}
static void tried(GObject *p,GAsyncResult *r,gpointer d){
    g_autofree gchar *out=NULL;gboolean ok=g_subprocess_communicate_utf8_finish(G_SUBPROCESS(p),r,&out,NULL,NULL);asking=FALSE;draw();
    GString *say=g_string_new(NULL);gboolean good=FALSE;gchar **all=g_strsplit(ok&&out?out:"","\n",-1);
    for(int i=0;all[i];i++){
        /* key<tab>value from `device try lines` */
        gchar **c=g_strsplit(all[i],"\t",-1);int n=(int)g_strv_length(c);
        if(n>4&&!strcmp(c[0],"ready")){good=TRUE;g_string_append_printf(say,T("%s\nПробное доказательство: %s с.\nСутки блоков займут примерно %s ч.\n","%s\nTrial proof: %s s.\nA day of blocks takes about %s h.\n"),c[1],c[3],c[4]);}
        if(n>2&&!strcmp(c[0],"failed"))g_string_append_printf(say,T("Не подошла программа %s: %s\n","Prover %s does not work: %s\n"),c[1],c[2]);
        if(n>2&&!strcmp(c[0],"none"))g_string_append_printf(say,"%s\n",c[ru?1:2]);
        g_strfreev(c);
    }
    g_strfreev(all);message(good?T("Видеокарта подходит","The card is good"):T("Считать пока не на чем","There is nothing to prove on yet"),say->str);g_string_free(say,TRUE);refresh();
}
static void on_try(GtkButton *b,gpointer p){
    const gchar *mode=or(gtk_combo_box_get_active_id(GTK_COMBO_BOX(device_box)),"auto");
    if(!strcmp(mode,"cpu")&&!sure(T("Проверить процессор?","Check the processor?"),T("Это займёт от нескольких минут до получаса, компьютер будет занят.","It takes a few minutes to half an hour and keeps the computer busy.")))return;
    g_autoptr(GError) e=NULL;GSubprocess *s=g_subprocess_new(G_SUBPROCESS_FLAGS_STDOUT_PIPE|G_SUBPROCESS_FLAGS_STDERR_SILENCE,&e,worker,"--node","device",mode,"try","lines",NULL);
    if(!s){message(T("Не получилось","That did not work"),e->message);return;}
    asking=TRUE;draw();g_subprocess_communicate_utf8_async(s,NULL,NULL,tried,NULL);g_object_unref(s);
}
static void on_logs(GtkButton *b,gpointer p){
    g_autofree gchar *d=g_build_filename(dir,"logs",NULL);g_mkdir_with_parents(d,0700);g_autofree gchar *u=g_filename_to_uri(d,NULL,NULL);g_autoptr(GError) e=NULL;
    if(!gtk_show_uri_on_window(GTK_WINDOW(win),u,GDK_CURRENT_TIME,&e))message(T("Журналы лежат здесь","The logs are here"),d);
}
static void copied(GObject *p,GAsyncResult *r,gpointer d){
    gboolean ok=g_subprocess_wait_check_finish(G_SUBPROCESS(p),r,NULL);g_autofree gchar *part=g_build_filename(dir,"start.part",NULL),*start=g_build_filename(dir,"start",NULL);
    asking=FALSE;if(!ok||g_rename(part,start))message(T("Точка не скопирована","The point was not copied"),part);
    refresh();
}
static void on_pick(GtkButton *b,gpointer p){
    GtkWidget *d=gtk_file_chooser_dialog_new(T("Папка с первой точкой","Folder with the first point"),GTK_WINDOW(win),GTK_FILE_CHOOSER_ACTION_SELECT_FOLDER,T("Отмена","Cancel"),GTK_RESPONSE_CANCEL,T("Выбрать","Choose"),GTK_RESPONSE_ACCEPT,NULL);
    g_autofree gchar *from=gtk_dialog_run(GTK_DIALOG(d))==GTK_RESPONSE_ACCEPT?gtk_file_chooser_get_filename(GTK_FILE_CHOOSER(d)):NULL;gtk_widget_destroy(d);if(!from)return;
    g_autofree gchar *dump=g_build_filename(from,"rangeproofs.dump",NULL),*plain=g_build_filename(from,"plain",NULL),*bal=g_build_filename(from,"balanced","balance.bin",NULL);
    if(!g_file_test(dump,G_FILE_TEST_IS_REGULAR)||!g_file_test(plain,G_FILE_TEST_IS_DIR)||!g_file_test(bal,G_FILE_TEST_IS_REGULAR)){
        message(T("Это не папка точки","This is not the folder of a point"),T("В ней должны быть plain, balanced и rangeproofs.dump.","It has to hold plain, balanced and rangeproofs.dump."));return;}
    g_mkdir_with_parents(dir,0700);g_autofree gchar *part=g_build_filename(dir,"start.part",NULL);
    if(g_file_test(part,G_FILE_TEST_EXISTS)){message(T("Осталась незаконченная копия, удалите её","An unfinished copy is left, delete it"),part);return;}
    GSubprocess *s=g_subprocess_new(0,NULL,"cp","-rL","--",from,part,NULL);if(!s)return;
    asking=TRUE;text(state,T("Копируется первая точка…","Copying the first point…"));g_subprocess_wait_check_async(s,NULL,copied,NULL);g_object_unref(s);
}
static void on_lang(GtkButton *b,gpointer p){ru=!ru;names();}

/* --- building --- */
static GtkWidget *add(GtkWidget *box,GtkWidget *w,const gchar *name,gboolean fill_it){if(name)gtk_widget_set_name(w,name);gtk_box_pack_start(GTK_BOX(box),w,fill_it,fill_it,0);return w;}
static GtkWidget *label(GtkWidget *box,const gchar *name,gboolean fill_it){GtkWidget *l=gtk_label_new("");gtk_label_set_xalign(GTK_LABEL(l),0);return add(box,l,name,fill_it);}
static GtkWidget *wrapped(GtkWidget *box,const gchar *name){GtkWidget *l=label(box,name,FALSE);gtk_label_set_line_wrap(GTK_LABEL(l),TRUE);gtk_label_set_max_width_chars(GTK_LABEL(l),70);gtk_label_set_selectable(GTK_LABEL(l),TRUE);gtk_widget_set_can_focus(l,FALSE);return l;}
static GtkWidget *box(GtkWidget *in,GtkOrientation o,int gap,const gchar *name){return add(in,gtk_box_new(o,gap),name,FALSE);}
static GtkWidget *button(GtkWidget *in,const gchar *name,GCallback f){GtkWidget *b=gtk_button_new_with_label("");g_signal_connect(b,"clicked",f,NULL);return add(in,b,name,FALSE);}
static GtkWidget *setting(GtkWidget *grid,int row,GtkWidget **caption,const gchar *key){
    *caption=gtk_label_new("");gtk_label_set_xalign(GTK_LABEL(*caption),0);gtk_grid_attach(GTK_GRID(grid),*caption,0,row,1,1);
    GtkWidget *c=gtk_combo_box_text_new();gtk_widget_set_hexpand(c,TRUE);gtk_grid_attach(GTK_GRID(grid),c,1,row,1,1);
    gtk_label_set_mnemonic_widget(GTK_LABEL(*caption),c);g_signal_connect(c,"changed",G_CALLBACK(on_choice),(gpointer)key);return c;
}
static void style(void){
    GtkCssProvider *css=gtk_css_provider_new();
    gtk_css_provider_load_from_data(css,"window,dialog{background:#101417;}window *{font-family:Sans;color:#f3f6f7;font-size:14px;}"
    "button,combobox button{border:1px solid transparent;box-shadow:none;background:#283138;padding:9px 14px;border-radius:8px;text-shadow:none;}button:hover{background:#35434a;}button:focus,combobox button:focus,checkbutton:focus{outline:2px solid #d6f66e;outline-offset:1px;}button:disabled{opacity:.55;}"
    "#go{background:#d6f66e;}#go label{color:#141a0d;font-weight:bold;}#header{font-size:24px;font-weight:bold;}#card{background:#191f23;border:1px solid #374249;border-radius:13px;padding:18px;}"
    "#dim{color:#b0c1c8;font-size:13px;}#num{font-size:22px;font-weight:bold;}#good{color:#d6f66e;font-size:20px;font-weight:bold;}#plain{font-size:20px;font-weight:bold;}#warn{color:#ffc36b;font-size:20px;font-weight:bold;}#warn-small{color:#ffc36b;font-size:13px;}#strong{font-weight:bold;}"
    "progress,progressbar trough{min-height:4px;border:0;background:#30393f;}progressbar progress{background:#d6f66e;}menu,menuitem{background:#283138;}menuitem:hover{background:#3b4a52;}check{background:#283138;border:1px solid #7b8b94;}check:checked{background:#d6f66e;color:#141a0d;}",-1,NULL);
    gtk_style_context_add_provider_for_screen(gdk_screen_get_default(),GTK_STYLE_PROVIDER(css),GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
}
static void build(void){
    const GtkOrientation V=GTK_ORIENTATION_VERTICAL,H=GTK_ORIENTATION_HORIZONTAL;
    gtk_window_set_title(GTK_WINDOW(win),"GSZKR");gtk_window_set_default_size(GTK_WINDOW(win),720,-1);gtk_container_set_border_width(GTK_CONTAINER(win),24);
    GtkWidget *v=gtk_box_new(V,16);gtk_container_add(GTK_CONTAINER(win),v);
    GtkWidget *r=box(v,H,12,NULL);title=label(r,"header",TRUE);lang=button(r,NULL,G_CALLBACK(on_lang));
    GtkWidget *c=box(v,V,12,"card");state=label(c,"plain",FALSE);detail=wrapped(c,"dim");pulse=add(c,gtk_progress_bar_new(),NULL,FALSE);gtk_widget_set_no_show_all(pulse,TRUE);
    r=box(c,H,14,NULL);gtk_box_set_homogeneous(GTK_BOX(r),TRUE);
    for(int i=0;i<3;i++){GtkWidget *k=add(r,gtk_box_new(V,4),NULL,TRUE);cap[i]=label(k,"dim",FALSE);val[i]=label(k,"num",FALSE);}
    address=wrapped(c,"dim");gtk_widget_set_no_show_all(address,TRUE);
    c=box(v,V,10,"card");r=box(c,H,12,NULL);card=label(r,"strong",TRUE);gtk_label_set_ellipsize(GTK_LABEL(card),PANGO_ELLIPSIZE_END);try_card=button(r,NULL,G_CALLBACK(on_try));
    card_note=wrapped(c,"dim");gtk_widget_set_no_show_all(card_note,TRUE);
    c=box(v,V,12,"card");serve_caption=label(c,"strong",FALSE);
    GtkWidget *g=add(c,gtk_grid_new(),NULL,FALSE);gtk_grid_set_row_spacing(GTK_GRID(g),10);gtk_grid_set_column_spacing(GTK_GRID(g),16);
    listen_box=setting(g,0,&serve_name,"listen");device_box=setting(g,1,&device_name,"prove");hours_box=setting(g,2,&hours_name,"hours");
    at_login=add(c,gtk_check_button_new_with_label(""),NULL,FALSE);g_signal_connect(at_login,"toggled",G_CALLBACK(on_login),NULL);
    list_caption=label(v,"strong",FALSE);gtk_widget_set_no_show_all(list_caption,TRUE);list=add(v,gtk_grid_new(),NULL,FALSE);gtk_grid_set_column_spacing(GTK_GRID(list),18);gtk_grid_set_row_spacing(GTK_GRID(list),6);
    r=box(v,H,10,NULL);go=button(r,"go",G_CALLBACK(on_go));gtk_widget_set_no_show_all(go,TRUE);pick=button(r,"go",G_CALLBACK(on_pick));gtk_widget_set_no_show_all(pick,TRUE);label(r,NULL,TRUE);logs=button(r,NULL,G_CALLBACK(on_logs));
}
int main(int argc,char **argv){
    const gchar *l=setlocale(LC_MESSAGES,"");ru=l&&g_str_has_prefix(l,"ru");setlocale(LC_NUMERIC,"C");
    gtk_disable_setlocale();
    if(!gtk_init_check(&argc,&argv)){fputs("No display. The station itself needs no window: systemctl --user start " SERVICE "\n",stderr);return 64;}
    g_autofree gchar *self=g_file_read_link("/proc/self/exe",NULL);if(!self)return 1;
    g_autofree gchar *root=g_path_get_dirname(self);worker=g_build_filename(root,"runtime","point-worker",NULL);
    dir=g_getenv("GSZKR_STATION")?g_strdup(g_getenv("GSZKR_STATION")):g_build_filename(g_get_user_data_dir(),"gszkr-station","data",NULL);
    rows=g_ptr_array_new_with_free_func((GDestroyNotify)g_strfreev);style();
    /* --picture FILE ru|en STATE_LINES running|stopped: draws once, for documentation and tests */
    gboolean picture=argc==6&&!strcmp(argv[1],"--picture");
    win=picture?gtk_offscreen_window_new():gtk_window_new(GTK_WINDOW_TOPLEVEL);build();
    if(picture){
        gchar *lines=NULL;if(!g_file_get_contents(argv[4],&lines,NULL,NULL))return 1;
        ru=!strcmp(argv[3],"ru");running=!strcmp(argv[5],"running");take(lines);gtk_widget_show_all(win);names();
        for(int i=0;i<30;i++){while(gtk_events_pending())gtk_main_iteration();g_usleep(10000);}
        GdkPixbuf *img=gtk_offscreen_window_get_pixbuf(GTK_OFFSCREEN_WINDOW(win));return img&&gdk_pixbuf_save(img,argv[2],"png",NULL,NULL)?0:1;
    }
    g_signal_connect(win,"destroy",G_CALLBACK(gtk_main_quit),NULL);
    refresh();filling=TRUE;gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(at_login),service("is-enabled",NULL));filling=FALSE;
    gtk_widget_show_all(win);names();g_timeout_add_seconds(3,tick,NULL);gtk_main();return 0;
}
