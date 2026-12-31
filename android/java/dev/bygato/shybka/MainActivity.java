package dev.bygato.shybka;

import android.app.Activity;
import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.database.Cursor;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Process;
import android.provider.OpenableColumns;
import android.provider.Settings;
import android.view.Display;
import android.view.DisplayCutout;
import android.view.View;
import android.view.Window;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.UUID;

/** Вікно програми. Малює все Rust, а тут лише те, що вміє сам Android: вибір файлів, «Поділитися», поворот. */
public class MainActivity extends NativeActivity {
    static { System.loadLibrary("shybka"); }
    static native void opened(String path);
    static native void coming(String name, boolean outside);
    static native void note(String text, boolean bad);
    static native void insets(int l, int t, int r, int b);

    private static final int PICK = 1, SAVE = 2;
    private String saving;

    @Override protected void onCreate(Bundle state) {
        Window w = getWindow();
        w.setStatusBarColor(Color.TRANSPARENT);
        w.setNavigationBarColor(Color.TRANSPARENT);
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams p = w.getAttributes();
            p.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            w.setAttributes(p);
        }
        // Найвища частота екрана за тієї самої роздільності: без прохання багато телефонів лишають 60 Гц.
        Display screen = getWindowManager().getDefaultDisplay();
        Display.Mode best = screen.getMode();
        for (Display.Mode m : screen.getSupportedModes()) if (m.getPhysicalWidth() == best.getPhysicalWidth() && m.getPhysicalHeight() == best.getPhysicalHeight() && m.getRefreshRate() > best.getRefreshRate()) best = m;
        WindowManager.LayoutParams fast = w.getAttributes();
        fast.preferredDisplayModeId = best.getModeId();
        w.setAttributes(fast);
        if (Build.VERSION.SDK_INT >= 29) w.setNavigationBarContrastEnforced(false);
        if (state != null) saving = state.getString("saving");
        super.onCreate(state);
        View v = w.getDecorView();
        layout(v, false);
        v.setOnApplyWindowInsetsListener((d, i) -> {
            int l = i.getSystemWindowInsetLeft(), t = i.getSystemWindowInsetTop(), r = i.getSystemWindowInsetRight(), b = i.getSystemWindowInsetBottom();
            if (Build.VERSION.SDK_INT >= 28 && i.getDisplayCutout() != null) {
                DisplayCutout c = i.getDisplayCutout();
                l = Math.max(l, c.getSafeInsetLeft()); t = Math.max(t, c.getSafeInsetTop()); r = Math.max(r, c.getSafeInsetRight()); b = Math.max(b, c.getSafeInsetBottom());
            }
            insets(l, t, r, b);
            return d.onApplyWindowInsets(i);
        });
        if (state == null && (getIntent().getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) == 0) from(getIntent());
    }
    @Override protected void onSaveInstanceState(Bundle b) { super.onSaveInstanceState(b); b.putString("saving", saving); }
    @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); setIntent(i); from(i); }
    @Override protected void onDestroy() {
        // Потік малювання сам не зупиняється, а вдруге в тому самому процесі не запуститься.
        Process.killProcess(Process.myPid());
    }

    private static void layout(View v, boolean light) {
        int f = View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION;
        if (light) f |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        v.setSystemUiVisibility(f);
    }

    // ---------- викликає Rust ----------

    public String lang() { return Locale.getDefault().getLanguage(); }
    public void hide() { runOnUiThread(() -> moveTaskToBack(true)); }
    /** Темні значки годинника й батареї у світлій темі. */
    public void bars(boolean light) {
        runOnUiThread(() -> {
            View v = getWindow().getDecorView();
            layout(v, light);
            if (Build.VERSION.SDK_INT >= 30 && v.getWindowInsetsController() != null) {
                int m = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                v.getWindowInsetsController().setSystemBarsAppearance(light ? m : 0, m);
            }
        });
    }
    /** Положення: 0 - авто, 1 - вертикально, 2 - горизонтально. flip - повертатися за телефоном: в авто в усі чотири боки, інакше лише на 180 градусів. */
    public void turn(int n, boolean flip) {
        runOnUiThread(() -> setRequestedOrientation(
            n == 1 ? (flip ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT : ActivityInfo.SCREEN_ORIENTATION_PORTRAIT)
            : n == 2 ? (flip ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE : ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE)
            : flip ? ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR : ActivityInfo.SCREEN_ORIENTATION_LOCKED));
    }
    /** Список програм у налаштуваннях Android: там скидають програму за замовчуванням. */
    public void apps() {
        runOnUiThread(() -> { try { startActivity(new Intent(Settings.ACTION_MANAGE_APPLICATIONS_SETTINGS)); } catch (ActivityNotFoundException e) { note("Немає програми для такого файлу", true); } });
    }
    public void pick() {
        runOnUiThread(() -> start(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true), PICK));
    }
    /** 0 - поділитися, 1 - зберегти, 2 - відкрити в іншій програмі. */
    public void send(String path, int how) {
        runOnUiThread(() -> {
            File f = new File(path);
            String type = Files.type(f.getName());
            if (how == 1) {
                saving = path;
                // Для моделей тип загальний, інакше деякі телефони дописують до назви зайве розширення.
                start(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(type.equals("image/png") ? type : "application/octet-stream").putExtra(Intent.EXTRA_TITLE, f.getName()), SAVE);
                return;
            }
            try {
                Uri u = Files.uri(this, f);
                Intent i = new Intent(how == 2 ? Intent.ACTION_VIEW : Intent.ACTION_SEND);
                if (how == 2) i.setDataAndType(u, type); else i.setType(type).putExtra(Intent.EXTRA_STREAM, u);
                i.setClipData(ClipData.newRawUri(f.getName(), u));
                i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                Intent c = Intent.createChooser(i, null);
                c.putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, new ComponentName[] { new ComponentName(this, MainActivity.class) });
                startActivity(c);
            } catch (IOException | ActivityNotFoundException e) { note("Немає програми для такого файлу", true); }
        });
    }
    private void start(Intent i, int code) {
        try { startActivityForResult(i, code); } catch (ActivityNotFoundException e) { note("Немає програми для такого файлу", true); }
    }

    // ---------- файли ----------

    @Override protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        if (result != Activity.RESULT_OK || data == null) return;
        if (code == PICK) {
            List<Uri> all = new ArrayList<>();
            ClipData c = data.getClipData();
            if (c != null) for (int i = 0; i < c.getItemCount(); i++) all.add(c.getItemAt(i).getUri());
            else if (data.getData() != null) all.add(data.getData());
            open(all, false);
        } else if (code == SAVE && saving != null && data.getData() != null) {
            File f = new File(saving);
            Uri to = data.getData();
            new Thread(() -> {
                // "wt" стирає старий вміст, якщо файл замінюють.
                try (InputStream in = new FileInputStream(f); OutputStream out = getContentResolver().openOutputStream(to, "wt")) { copy(in, out); note("Файл збережено", false); }
                catch (IOException | RuntimeException e) { note("Не вдалося зберегти файл", true); }
            }).start();
        }
    }
    @SuppressWarnings("deprecation")
    private void from(Intent i) {
        if (i == null) return;
        Uri u = Intent.ACTION_VIEW.equals(i.getAction()) ? i.getData() : Intent.ACTION_SEND.equals(i.getAction()) ? (Uri) i.getParcelableExtra(Intent.EXTRA_STREAM) : null;
        // Лише дані від інших програм: шлях до власних файлів сюди підсунути не можна.
        if (u != null && "content".equals(u.getScheme())) open(new ArrayList<>(Arrays.asList(u)), true);
    }
    /** Копіює вибране у власну теку: так модель відкриється знову зі списку останніх. Разом із OBJ можна вибрати MTL і текстури. */
    private void open(List<Uri> all, boolean outside) {
        if (all.isEmpty()) return;
        coming(name(all.get(0)), outside);
        new Thread(() -> {
            StringBuilder key = new StringBuilder();
            for (Uri u : all) key.append(u).append('\n');
            String id = UUID.nameUUIDFromBytes(key.toString().getBytes()).toString();
            File dir = new File(getFilesDir(), "models/" + id), tmp = new File(getCacheDir(), id + "-" + System.nanoTime());
            try {
                if (!tmp.mkdirs()) throw new IOException("mkdirs");
                String first = null;
                for (Uri u : all) {
                    String n = name(u);
                    try (InputStream in = getContentResolver().openInputStream(u); OutputStream out = new FileOutputStream(new File(tmp, n))) {
                        if (in == null) throw new IOException("null");
                        copy(in, out);
                    }
                    if (first == null && !extra(n)) first = n;
                }
                if (first == null) first = name(all.get(0));
                wipe(dir);
                dir.getParentFile().mkdirs();
                if (!tmp.renameTo(dir)) throw new IOException("rename");
                opened(new File(dir, first).getPath());
            } catch (IOException | RuntimeException e) {
                wipe(tmp);
                coming("", outside);
                note("Не вдалося прочитати вибраний файл", true);
            }
        }).start();
    }
    /** Супутні файли моделі: матеріали й текстури. */
    private static boolean extra(String n) { return n.toLowerCase().matches(".*\\.(mtl|bin|png|jpe?g|bmp|tga|webp|txt)"); }
    private String name(Uri u) {
        String n = null;
        try (Cursor c = getContentResolver().query(u, new String[] { OpenableColumns.DISPLAY_NAME }, null, null, null)) { if (c != null && c.moveToFirst()) n = c.getString(0); }
        catch (RuntimeException e) { /* візьмемо з адреси */ }
        if (n == null) n = u.getLastPathSegment();
        if (n == null) n = "model";
        n = n.substring(n.lastIndexOf('/') + 1).replaceAll("[\\x00-\\x1f\\\\:*?\"<>|]", "_");
        if (n.isEmpty() || n.equals(".") || n.equals("..")) n = "model";
        if (n.indexOf('.') < 0) {
            String t = null;
            try { t = getContentResolver().getType(u); } catch (RuntimeException e) { /* без типу */ }
            if (t != null) n += t.contains("stl") || t.endsWith("/sla") ? ".stl" : t.contains("3mf") || t.contains("3dmanufacturing") ? ".3mf" : t.endsWith("/obj") ? ".obj" : t.startsWith("model/gltf-binary") ? ".glb"
                : t.contains("step") || t.endsWith("/p21") ? ".step" : t.contains("iges") ? ".igs" : t.contains("dxf") ? ".dxf" : t.contains("usdz") ? ".usdz" : t.contains("collada") ? ".dae" : t.contains("vrml") ? ".wrl" : t.endsWith("ply") ? ".ply" : t.contains("amf") ? ".amf" : "";
        }
        return n;
    }
    private static void copy(InputStream in, OutputStream out) throws IOException {
        byte[] b = new byte[1 << 16];
        for (int n; (n = in.read(b)) > 0; ) out.write(b, 0, n);
    }
    private static void wipe(File f) {
        File[] l = f.listFiles();
        if (l != null) for (File x : l) wipe(x);
        f.delete();
    }
}
