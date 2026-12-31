package dev.dncode.ide;

import android.app.Application;

import dev.dncode.ide.core.Core;

public class App extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        Core.init(this);
    }
}
