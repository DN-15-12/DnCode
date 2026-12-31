package dev.dncode.ide;

import android.content.Context;
import android.util.Log;

import org.eclipse.tm4e.core.registry.IThemeSource;

import io.github.rosemoe.sora.langs.textmate.TextMateColorScheme;
import io.github.rosemoe.sora.langs.textmate.TextMateLanguage;
import io.github.rosemoe.sora.langs.textmate.registry.FileProviderRegistry;
import io.github.rosemoe.sora.langs.textmate.registry.GrammarRegistry;
import io.github.rosemoe.sora.langs.textmate.registry.ThemeRegistry;
import io.github.rosemoe.sora.langs.textmate.registry.model.ThemeModel;
import io.github.rosemoe.sora.langs.textmate.registry.provider.AssetsFileResolver;
import io.github.rosemoe.sora.widget.CodeEditor;

/** TextMate grammar and theme registration (once per process). */
final class Highlighting {
    private static boolean loaded;

    private Highlighting() {
    }

    private static synchronized boolean load(Context context) {
        if (loaded) {
            return true;
        }
        try {
            FileProviderRegistry.getInstance().addFileProvider(
                    new AssetsFileResolver(context.getApplicationContext().getAssets()));
            for (String name : new String[]{"dncode-dark", "dncode-light"}) {
                String path = "textmate/" + name + ".json";
                ThemeModel model = new ThemeModel(
                        IThemeSource.fromInputStream(
                                FileProviderRegistry.getInstance().tryGetInputStream(path), path, null),
                        name);
                model.setDark(name.endsWith("dark"));
                ThemeRegistry.getInstance().loadTheme(model);
            }
            GrammarRegistry.getInstance().loadGrammars("textmate/languages.json");
            loaded = true;
        } catch (Exception e) {
            Log.e("DnCode", "TextMate tidak bisa dimuat", e);
        }
        return loaded;
    }

    /** Without highlighting the editor still works as a plain text editor. */
    static void apply(CodeEditor editor, boolean dark, boolean rust) {
        if (!load(editor.getContext())) {
            return;
        }
        try {
            ThemeRegistry.getInstance().setTheme(dark ? "dncode-dark" : "dncode-light");
            editor.setColorScheme(TextMateColorScheme.create(ThemeRegistry.getInstance()));
            if (rust) {
                // Completion comes from rust-analyzer, not from TextMate identifiers.
                editor.setEditorLanguage(TextMateLanguage.create("source.rust", false));
            }
        } catch (Exception e) {
            Log.e("DnCode", "Highlighting gagal diterapkan", e);
        }
    }
}
