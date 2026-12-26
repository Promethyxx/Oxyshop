package io.github.promethyxx.oxyshop;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Lets the user pick a file and copies it where the app asked, since a NativeActivity cannot
 * receive the result of the system picker. The app watches for the file, or for its ".cancelled"
 * or ".failed" marker.
 */
public class ImportActivity extends Activity {
    private static final int PICK = 1;
    private static final long MAX_BYTES = 10L * 1024 * 1024;

    @Override
    protected void onCreate(Bundle state) {
        setTheme(android.R.style.Theme_Translucent_NoTitleBar);
        super.onCreate(state);
        if (state != null) {
            return;
        }
        Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        pick.addCategory(Intent.CATEGORY_OPENABLE);
        pick.setType("*/*");
        startActivityForResult(pick, PICK);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        String path = getIntent().getStringExtra("path");
        if (request == PICK && path != null) {
            if (result != RESULT_OK || data == null || data.getData() == null) {
                mark(path + ".cancelled");
            } else if (!copy(data.getData(), path)) {
                mark(path + ".failed");
            }
        }
        finish();
    }

    private boolean copy(Uri source, String path) {
        File part = new File(path + ".part");
        try (InputStream in = getContentResolver().openInputStream(source);
                OutputStream out = new FileOutputStream(part)) {
            if (in == null) {
                return false;
            }
            byte[] buffer = new byte[8192];
            long total = 0;
            int read;
            while ((read = in.read(buffer)) != -1) {
                total += read;
                if (total > MAX_BYTES) {
                    return false;
                }
                out.write(buffer, 0, read);
            }
        } catch (IOException | SecurityException e) {
            return false;
        }
        return part.renameTo(new File(path));
    }

    private void mark(String path) {
        try {
            new File(path).createNewFile();
        } catch (IOException e) {
            android.util.Log.w("Oxyshop", "import: " + e);
        }
    }
}
