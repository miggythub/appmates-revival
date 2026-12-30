package com.revival.appmates;

import android.os.Bundle;
import android.view.WindowManager;
import org.libsdl.app.SDLActivity;

/** Runs the game itself, in its own process so every start is a clean one. */
public class GameActivity extends SDLActivity {
    @Override protected String[] getLibraries() { return new String[]{"SDL2", "touchHLE"}; }
    @Override protected String getMainSharedObject() { return getContext().getApplicationInfo().nativeLibraryDir + "/libtouchHLE.so"; }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (!mBrokenLibraries) setWindowStyle(true);
    }
    @Override public void onWindowFocusChanged(boolean f) { super.onWindowFocusChanged(f); if (f && !mBrokenLibraries) setWindowStyle(true); }
    @Override protected void onDestroy() { super.onDestroy(); System.exit(0); }
}
