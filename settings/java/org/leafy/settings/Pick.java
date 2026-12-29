package org.leafy.settings;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import java.io.File;
import java.io.InputStream;
import java.io.OutputStream;

/** Asks for the film and keeps a copy: the original may go away. */
public final class Pick extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (state == null && getIntent().hasExtra("module")) startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/zip"), 1);
        else if (state == null) startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(getIntent().hasExtra("wall") ? "image/*" : "*/*").putExtra(Intent.EXTRA_MIME_TYPES, getIntent().hasExtra("wall") ? new String[] {"image/*"} : getIntent().hasExtra("boot") ? new String[] {"image/*", "video/*", "application/zip"} : new String[] {"video/*", "image/*"}), 1);
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        if (result == RESULT_OK && data != null && data.getData() != null) {
            new Thread(() -> {
                File part = new File(getFilesDir(), "film.new");
                try (InputStream in = getContentResolver().openInputStream(data.getData()); OutputStream out = new java.io.FileOutputStream(part)) {
                    if (getIntent().hasExtra("wall")) {
                        Walls.keep(this, in);
                        return;
                    }
                    in.transferTo(out);
                    if (getIntent().hasExtra("boot")) {
                        try {
                            Boot.own(this, part);
                            // Chosen again, it is another one all the same.
                            Store.set(this, "look.boot", "leafy");
                            Store.set(this, "look.boot", "own");
                        } finally {
                            part.delete();
                        }
                        return;
                    }
                    if (getIntent().hasExtra("module")) {
                        part.renameTo(new File(getFilesDir(), "module.zip"));
                        File word = new File(getFilesDir(), "do.new");
                        java.nio.file.Files.writeString(word.toPath(), "do.module_install");
                        word.renameTo(new File(getFilesDir(), "do"));
                        return;
                    }
                    part.renameTo(Wall.film(this));
                    Store.set(this, "wall.effect", "film");
                } catch (java.io.IOException | RuntimeException e) {
                    android.util.Log.w("leafy", "film", e);
                }
            }).start();
        }
        finish();
    }
}
