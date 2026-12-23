package dev.bygato.shybka;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;

/** Дає іншим програмам прочитати файл, яким людина ділиться. Лише теки out і models, лише читання. */
public class Files extends ContentProvider {
    static Uri uri(Context c, File f) throws IOException {
        String root = c.getFilesDir().getCanonicalPath() + "/", path = f.getCanonicalPath();
        if (!path.startsWith(root)) throw new IOException(path);
        return new Uri.Builder().scheme("content").authority(c.getPackageName() + ".files").path(path.substring(root.length())).build();
    }
    static String type(String name) {
        String n = name.toLowerCase();
        if (n.endsWith(".png")) return "image/png";
        if (n.endsWith(".stl")) return "model/stl";
        if (n.endsWith(".3mf")) return "model/3mf";
        if (n.endsWith(".obj")) return "model/obj";
        return "application/octet-stream";
    }
    private File file(Uri u) throws FileNotFoundException {
        try {
            String root = getContext().getFilesDir().getCanonicalPath() + "/";
            File f = new File(root, u.getPath()).getCanonicalFile();
            if ((f.getPath().startsWith(root + "out/") || f.getPath().startsWith(root + "models/")) && f.isFile()) return f;
        } catch (IOException e) { /* нижче */ }
        throw new FileNotFoundException(u.toString());
    }
    @Override public boolean onCreate() { return true; }
    @Override public ParcelFileDescriptor openFile(Uri u, String mode) throws FileNotFoundException { return ParcelFileDescriptor.open(file(u), ParcelFileDescriptor.MODE_READ_ONLY); }
    @Override public String getType(Uri u) { return type(u.getPath()); }
    @Override public Cursor query(Uri u, String[] want, String s, String[] a, String o) {
        String[] cols = want != null ? want : new String[] { OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE };
        MatrixCursor c = new MatrixCursor(cols, 1);
        try {
            File f = file(u);
            Object[] row = new Object[cols.length];
            for (int i = 0; i < cols.length; i++) row[i] = OpenableColumns.DISPLAY_NAME.equals(cols[i]) ? f.getName() : OpenableColumns.SIZE.equals(cols[i]) ? (Object) f.length() : null;
            c.addRow(row);
        } catch (FileNotFoundException e) { /* порожня відповідь */ }
        return c;
    }
    @Override public Uri insert(Uri u, ContentValues v) { return null; }
    @Override public int delete(Uri u, String s, String[] a) { return 0; }
    @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
}
