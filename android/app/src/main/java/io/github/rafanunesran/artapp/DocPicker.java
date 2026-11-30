package io.github.rafanunesran.artapp;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Tela invisível que abre o seletor de arquivos do Android (Storage Access Framework) para
 * exportar ("Salvar em…") ou importar um arquivo. A pessoa escolhe qualquer pasta ou provedor:
 * armazenamento do aparelho, cartão SD, Google Drive, OneDrive, Dropbox... A NativeActivity não
 * recebe onActivityResult, por isso esta Activity à parte. O Rust (platform.rs) chama
 * {@link #save}/{@link #open} por JNI e consulta {@link #result} a cada quadro.
 */
public final class DocPicker extends Activity {
    private static final int REQUEST = 1;
    private static final String MODE = "mode";
    private static final String SRC = "src";
    private static final String MIME = "mime";
    private static final String NAME = "name";
    private static final String MIMES = "mimes";
    private static final String DEST = "dest";

    /**
     * null = seletor aberto (ou copiando), "" = cancelado, "!erro", ou o resultado: ao exportar,
     * o nome do arquivo criado; ao importar, "caminho local\tnome original".
     */
    private static volatile String result = "";

    /** Exporta o arquivo local `src`: a pessoa escolhe onde e com que nome gravar. */
    public static String save(Context c, String src, String mime, String name) {
        Intent i = new Intent(c, DocPicker.class);
        i.putExtra(MODE, "save");
        i.putExtra(SRC, src);
        i.putExtra(MIME, mime);
        i.putExtra(NAME, name);
        return start(c, i);
    }

    /**
     * Importa um arquivo: a pessoa escolhe de onde (`mimes` separados por vírgula) e ele é
     * copiado para a pasta local `dest`.
     */
    public static String open(Context c, String mimes, String dest) {
        Intent i = new Intent(c, DocPicker.class);
        i.putExtra(MODE, "open");
        i.putExtra(MIMES, mimes);
        i.putExtra(DEST, dest);
        return start(c, i);
    }

    private static String start(Context c, Intent i) {
        result = null;
        try {
            i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            c.startActivity(i);
            return null;
        } catch (Exception e) {
            result = "";
            return e.toString();
        }
    }

    public static String result() {
        return result;
    }

    private String mode;
    private Intent args;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        args = getIntent();
        mode = args.getStringExtra(MODE);
        if (state != null) {
            return; // recriada (giro de tela): o seletor já está aberto
        }
        Intent i;
        if ("save".equals(mode)) {
            i = new Intent(Intent.ACTION_CREATE_DOCUMENT);
            i.addCategory(Intent.CATEGORY_OPENABLE);
            i.setType(args.getStringExtra(MIME));
            i.putExtra(Intent.EXTRA_TITLE, args.getStringExtra(NAME));
        } else {
            i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            i.addCategory(Intent.CATEGORY_OPENABLE);
            String mimes = args.getStringExtra(MIMES);
            String[] list = mimes == null || mimes.isEmpty()
                    ? new String[] {"*/*"} : mimes.split(",");
            i.setType(list.length == 1 ? list[0] : "*/*");
            if (list.length > 1) {
                i.putExtra(Intent.EXTRA_MIME_TYPES, list);
            }
        }
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        try {
            startActivityForResult(i, REQUEST);
        } catch (Exception e) {
            result = "!" + e;
            finish();
        }
    }

    @Override
    protected void onActivityResult(int request, int code, Intent data) {
        super.onActivityResult(request, code, data);
        final Uri uri = (code == RESULT_OK && data != null) ? data.getData() : null;
        if (uri == null) {
            result = "";
            finish();
            return;
        }
        final Context app = getApplicationContext();
        final String m = mode;
        final Intent a = args;
        // Copiar pode demorar (Drive, arquivo grande): fora da thread da interface.
        new Thread(() -> {
            String r;
            try {
                r = "save".equals(m)
                        ? write(app, uri, a.getStringExtra(SRC))
                        : read(app, uri, a.getStringExtra(DEST));
            } catch (Throwable e) {
                r = "!" + e;
            }
            result = r;
        }).start();
        finish();
    }

    private static void copy(InputStream in, OutputStream out) throws Exception {
        byte[] buf = new byte[1 << 16];
        int n;
        while ((n = in.read(buf)) > 0) {
            out.write(buf, 0, n);
        }
    }

    private static String displayName(ContentResolver r, Uri uri) {
        try (Cursor c = r.query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null,
                null)) {
            if (c != null && c.moveToFirst() && c.getString(0) != null) {
                return c.getString(0);
            }
        } catch (Exception e) {
            // sem nome: usa o fim da URI
        }
        String last = uri.getLastPathSegment();
        return last == null ? "arquivo" : last;
    }

    private static String write(Context c, Uri uri, String src) throws Exception {
        ContentResolver r = c.getContentResolver();
        OutputStream out;
        try {
            out = r.openOutputStream(uri, "wt");
        } catch (Exception e) {
            out = r.openOutputStream(uri, "w"); // provedor sem "truncar"
        }
        if (out == null) {
            return "!o local escolhido não aceitou o arquivo";
        }
        try (InputStream in = new FileInputStream(src); OutputStream o = out) {
            copy(in, o);
        }
        return displayName(r, uri);
    }

    private static String read(Context c, Uri uri, String dest) throws Exception {
        ContentResolver r = c.getContentResolver();
        String name = displayName(r, uri).replace('/', '-').replace('\\', '-');
        if (name.startsWith(".")) {
            name = "_" + name;
        }
        File dir = new File(dest);
        if (!dir.isDirectory() && !dir.mkdirs()) {
            return "!não foi possível criar " + dir;
        }
        File f = new File(dir, name);
        try (InputStream in = r.openInputStream(uri);
                OutputStream out = new FileOutputStream(f)) {
            if (in == null) {
                return "!não foi possível ler o arquivo escolhido";
            }
            copy(in, out);
        }
        return f.getAbsolutePath() + "\t" + name;
    }
}
