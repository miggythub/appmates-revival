package com.revival.appmates;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.*;
import android.content.pm.ActivityInfo;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.*;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.util.*;
import java.util.zip.*;

/** First screen: pick the game file once, choose cheats, play. */
public class StartActivity extends Activity {
    static final String[][] CHEATS = {
        {"items_unlocked", "Everything unlocked", "All cars, items, places and mini games. No toys or store needed."},
        {"starting_coins", "100,000 coins", "You start every session with plenty of coins."},
        {"skip_tutorial", "Skip the tutorial", "Go straight to free driving."},
        {"warp_waypoint", "Jump to the map pin", "Drop the green pin on the map and you are there at once."},
        {"high_speed", "High speed", "A hidden setting for faster driving."},
        {"spawn_all_coins", "Coins everywhere", "Puts out every coin on the map."},
    };
    static final boolean[] DEFAULTS = {true, true, true, false, false, false};
    LinearLayout root; TextView status; ProgressBar bar; volatile boolean busy;

    File base() { return getExternalFilesDir(null); }
    File app() { return new File(base(), "CarsAppMates.app"); }
    int dp(int v) { return (int) (v * getResources().getDisplayMetrics().density); }
    SharedPreferences prefs() { return getSharedPreferences("cheats", 0); }

    @Override public void onCreate(Bundle b) { super.onCreate(b); build(); }

    TextView text(String s, int size, int color) {
        TextView t = new TextView(this); t.setText(s); t.setTextSize(size); t.setTextColor(color);
        t.setPadding(0, dp(4), 0, dp(4)); root.addView(t); return t;
    }
    Button button(String s, int color, View.OnClickListener l) {
        Button x = new Button(this); x.setText(s); x.setTextSize(18); x.setTextColor(Color.WHITE); x.setAllCaps(false);
        GradientDrawable d = new GradientDrawable(); d.setColor(color); d.setCornerRadius(dp(12)); x.setBackground(d);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-1, dp(60)); p.topMargin = dp(14);
        x.setOnClickListener(l); root.addView(x, p); return x;
    }
    void build() {
        ScrollView sc = new ScrollView(this); sc.setBackgroundColor(0xFF16181D); sc.setFillViewport(true);
        root = new LinearLayout(this); root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(dp(28), dp(36), dp(28), dp(28)); sc.addView(root); setContentView(sc);
        text("AppMATes Revival", 30, Color.WHITE);
        text("Version 0.7. An unofficial fan project. Plays your own copy of Cars 2 AppMATes.", 15, 0xFFB8BDC8);
        if (!app().isDirectory()) {
            text("One step first: choose your game file. It is the one named Cars 2 AppMATes 2.1.0, ending in .ipa. The app copies it once, which needs about 500 MB of free space.", 18, 0xFFE6E8EE);
            button("Choose game file", 0xFFC62828, new View.OnClickListener() { public void onClick(View v) { if (!busy) pick(); } });
            bar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal); bar.setMax(1000); bar.setVisibility(View.GONE);
            LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-1, -2); p.topMargin = dp(18); root.addView(bar, p);
            status = text("", 16, 0xFFFFD54F);
        } else {
            button("Play", 0xFFC62828, new View.OnClickListener() { public void onClick(View v) { play(); } });
            text("Cheats", 22, Color.WHITE).setPadding(0, dp(24), 0, dp(4));
            for (int i = 0; i < CHEATS.length; i++) {
                final String key = CHEATS[i][0];
                Switch s = new Switch(this); s.setText(CHEATS[i][1]); s.setTextSize(18); s.setTextColor(0xFFE6E8EE); s.setMinHeight(dp(48));
                s.setChecked(prefs().getBoolean(key, DEFAULTS[i]));
                s.setOnCheckedChangeListener(new CompoundButton.OnCheckedChangeListener() {
                    public void onCheckedChanged(CompoundButton c, boolean on) { prefs().edit().putBoolean(key, on).apply(); } });
                root.addView(s); text(CHEATS[i][2], 14, 0xFFB8BDC8);
            }
            text("How to drive", 22, Color.WHITE).setPadding(0, dp(24), 0, dp(4));
            text("Tap the little car in the bottom left corner, then Change Car, and pick any car. Put two fingers on the glass, one on each side of the car, as if you were holding it. Slide or turn both fingers to drive.", 16, 0xFFE6E8EE);
            button("Save a problem report", 0xFF3A3F4B, new View.OnClickListener() { public void onClick(View v) { report(); } });
            button("Start over (erase my progress)", 0xFF3A3F4B, new View.OnClickListener() { public void onClick(View v) { erase(); } });
        }
    }
    void say(final String s) { runOnUiThread(new Runnable() { public void run() { if (status != null) status.setText(s); else Toast.makeText(StartActivity.this, s, Toast.LENGTH_LONG).show(); } }); }

    void play() {
        try {
            FileWriter w = new FileWriter(new File(base(), "cheats.txt"));
            for (int i = 0; i < CHEATS.length; i++) if (prefs().getBoolean(CHEATS[i][0], DEFAULTS[i])) w.write(CHEATS[i][0] + "\n");
            w.close();
        } catch (IOException e) { say("Could not save the cheat choices: " + e.getMessage()); }
        // A save file left empty by a crash would stop the game from starting.
        clean(new File(base(), "touchHLE_sandbox"));
        stopOldGame();
        startActivity(new Intent(this, GameActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
    }
    /** Always start fresh: a game left behind in the background never comes back properly. */
    void stopOldGame() {
        try {
            android.app.ActivityManager am = (android.app.ActivityManager) getSystemService(ACTIVITY_SERVICE);
            for (android.app.ActivityManager.RunningAppProcessInfo p : am.getRunningAppProcesses())
                if (p.processName.endsWith(":game")) android.os.Process.killProcess(p.pid);
            Thread.sleep(300);
        } catch (Exception e) { }
    }
    void clean(File d) {
        File[] l = d.listFiles(); if (l == null) return;
        for (File f : l) if (f.isDirectory()) clean(f); else if (f.length() == 0 && f.getName().startsWith("Profile")) f.delete();
    }
    static void wipe(File d) { File[] l = d.listFiles(); if (l != null) for (File f : l) wipe(f); d.delete(); }
    void erase() {
        new AlertDialog.Builder(this).setMessage("Erase your saved game and start again?").setNegativeButton("Cancel", null)
            .setPositiveButton("Erase", new DialogInterface.OnClickListener() { public void onClick(DialogInterface d, int w) {
                wipe(new File(base(), "touchHLE_sandbox")); say("Done. Your next game starts fresh."); } }).show();
    }

    void pick() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT); i.addCategory(Intent.CATEGORY_OPENABLE); i.setType("*/*");
        startActivityForResult(i, 1);
    }
    @Override protected void onActivityResult(int r, int code, final Intent d) {
        super.onActivityResult(r, code, d);
        if (r != 1 || code != RESULT_OK || d == null || d.getData() == null) return;
        busy = true; bar.setVisibility(View.VISIBLE); setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_LOCKED);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        new Thread() { public void run() {
            String err = null;
            try { unpack(d.getData()); } catch (Throwable t) { err = t.getMessage() == null ? t.toString() : t.getMessage(); }
            final String e = err;
            runOnUiThread(new Runnable() { public void run() {
                busy = false; bar.setVisibility(View.GONE);
                if (e == null) { status = null; build(); } else status.setText(e); } });
        } }.start();
    }
    void unpack(Uri uri) throws Exception {
        say("Opening the file...");
        ParcelFileDescriptor pfd = getContentResolver().openFileDescriptor(uri, "r");
        File tmp = new File(base(), "game.ipa"); ZipFile z;
        try { z = new ZipFile("/proc/self/fd/" + pfd.getFd()); }
        catch (IOException first) {
            // Some file apps hand out streams instead of real files.
            InputStream in = getContentResolver().openInputStream(uri); copy(in, tmp, 0, 0); in.close();
            try { z = new ZipFile(tmp); } catch (IOException e) { tmp.delete(); throw new Exception("That is not an .ipa file, or it did not download completely. Please choose the Cars 2 AppMATes 2.1.0 file."); }
        }
        File out = new File(base(), "unpacking"); wipe(out); out.mkdirs();
        try {
            final String pre = "Payload/CarsAppMates.app/";
            ZipEntry exe = z.getEntry(pre + "CarsAppMates");
            if (exe == null) throw new Exception("That file is not Cars 2 AppMATes. Please choose the Cars 2 AppMATes 2.1.0 file.");
            DataInputStream di = new DataInputStream(z.getInputStream(exe)); byte[] head = new byte[65536]; di.readFully(head); di.close();
            if (locked(head)) throw new Exception("This copy is locked by the App Store, so it can't be played. Please choose the version 2.1.0 file.");
            long total = 0, done = 0;
            ArrayList<ZipEntry> list = new ArrayList<ZipEntry>();
            for (Enumeration<? extends ZipEntry> en = z.entries(); en.hasMoreElements();) {
                ZipEntry e = en.nextElement(); String n = e.getName();
                if (!n.startsWith(pre) || e.isDirectory() || n.endsWith(".meta") || n.contains("..")) continue;
                list.add(e); total += e.getSize();
            }
            if (base().getUsableSpace() < total + 60000000L) throw new Exception("Not enough free space. Please free up about " + (total + 60000000L - base().getUsableSpace()) / 1000000 + " MB and try again.");
            say("Copying the game. This takes a minute or two...");
            for (ZipEntry e : list) {
                File f = new File(out, e.getName().substring(pre.length())); f.getParentFile().mkdirs();
                InputStream in = z.getInputStream(e); done = copy(in, f, done, total); in.close();
            }
        } catch (Exception e) { wipe(out); throw e; }
        finally { z.close(); pfd.close(); tmp.delete(); }
        wipe(app());
        if (!out.renameTo(app())) throw new Exception("Could not finish copying. Please try again.");
    }
    long copy(InputStream in, File f, long done, long total) throws IOException {
        byte[] buf = new byte[262144]; int n; OutputStream o = new FileOutputStream(f);
        while ((n = in.read(buf)) > 0) { o.write(buf, 0, n); done += n; if (total > 0) bar.setProgress((int) (done * 1000 / total)); }
        o.close(); return done;
    }
    static int le(byte[] b, int o) { return (b[o] & 255) | (b[o + 1] & 255) << 8 | (b[o + 2] & 255) << 16 | (b[o + 3] & 255) << 24; }
    /** Look for an encryption command with a non-zero mode in the program header. */
    static boolean locked(byte[] b) {
        int o = 0;
        if (le(b, 0) == 0xBEBAFECA) o = (b[16] & 255) << 24 | (b[17] & 255) << 16 | (b[18] & 255) << 8 | (b[19] & 255);
        if (o + 28 > b.length || le(b, o) != 0xFEEDFACE) return false;
        int n = le(b, o + 16), p = o + 28;
        for (int i = 0; i < n && p + 20 <= b.length; i++) { if (le(b, p) == 0x21 && le(b, p + 16) != 0) return true; p += le(b, p + 4); }
        return false;
    }

    void report() {
        try {
            StringBuilder s = new StringBuilder("AppMATes Revival 0.7\n" + Build.MANUFACTURER + " " + Build.MODEL + " Android " + Build.VERSION.RELEASE + " " + Arrays.toString(Build.SUPPORTED_ABIS) + "\n\n");
            File log = new File(base(), "touchHLE_log.txt");
            if (log.exists()) {
                RandomAccessFile r = new RandomAccessFile(log, "r"); long len = r.length();
                byte[] a = new byte[(int) Math.min(len, 60000)]; r.readFully(a); s.append(new String(a));
                if (len > 60000) { long from = Math.max(60000, len - 400000); r.seek(from); byte[] c = new byte[(int) (len - from)]; r.readFully(c); s.append("\n.....\n").append(new String(c)); }
                r.close();
            } else s.append("(no game log)\n");
            s.append("\n===== system log =====\n");
            InputStream in = Runtime.getRuntime().exec(new String[]{"logcat", "-d", "-t", "3000"}).getInputStream();
            byte[] buf = new byte[65536]; int n; while ((n = in.read(buf)) > 0) s.append(new String(buf, 0, n));
            String name = "appmates-report-" + System.currentTimeMillis() / 1000 + ".txt";
            OutputStream o;
            if (Build.VERSION.SDK_INT >= 29) {
                ContentValues v = new ContentValues(); v.put("_display_name", name); v.put("mime_type", "text/plain"); v.put("relative_path", "Download");
                o = getContentResolver().openOutputStream(getContentResolver().insert(Uri.parse("content://media/external/downloads"), v));
            } else o = new FileOutputStream(new File(base(), name));
            o.write(s.toString().getBytes("UTF-8")); o.close();
            new AlertDialog.Builder(this).setMessage("Saved in your Downloads folder as " + name + ". Attach that file if you report a problem.").setPositiveButton("OK", null).show();
        } catch (Throwable t) { say("Could not save the report: " + t); }
    }
}
