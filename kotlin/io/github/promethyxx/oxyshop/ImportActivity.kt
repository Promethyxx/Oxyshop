package io.github.promethyxx.oxyshop

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.Log
import java.io.File
import java.io.FileOutputStream
import java.io.IOException

/**
 * Lets the user pick a file and copies it where the app asked, since a NativeActivity cannot
 * receive the result of the system picker. The app watches for the file, or for its ".cancelled"
 * or ".failed" marker.
 */
class ImportActivity : Activity() {
    override fun onCreate(state: Bundle?) {
        setTheme(android.R.style.Theme_Translucent_NoTitleBar)
        super.onCreate(state)
        if (state != null) {
            return
        }
        val pick = Intent(Intent.ACTION_OPEN_DOCUMENT)
        pick.addCategory(Intent.CATEGORY_OPENABLE)
        pick.type = "*/*"
        startActivityForResult(pick, PICK)
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        val path = intent.getStringExtra("path")
        if (request == PICK && path != null) {
            val source = data?.data
            if (result != RESULT_OK || source == null) {
                mark("$path.cancelled")
            } else if (!copy(source, path)) {
                mark("$path.failed")
            }
        }
        finish()
    }

    private fun copy(source: Uri, path: String): Boolean {
        val part = File("$path.part")
        try {
            val input = contentResolver.openInputStream(source) ?: return false
            input.use {
                FileOutputStream(part).use { output ->
                    val buffer = ByteArray(8192)
                    var total = 0L
                    while (true) {
                        val read = input.read(buffer)
                        if (read == -1) {
                            break
                        }
                        total += read
                        if (total > MAX_BYTES) {
                            return false
                        }
                        output.write(buffer, 0, read)
                    }
                }
            }
        } catch (e: IOException) {
            return false
        } catch (e: SecurityException) {
            return false
        }
        return part.renameTo(File(path))
    }

    private fun mark(path: String) {
        try {
            File(path).createNewFile()
        } catch (e: IOException) {
            Log.w("Oxyshop", "import: $e")
        }
    }

    private companion object {
        const val PICK = 1
        const val MAX_BYTES = 10L * 1024 * 1024
    }
}
