package work.mousse.mobile

import android.app.Application
import android.content.Context

class MousseApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        Verifier.initialize(this)
    }
}

internal object Verifier {
    init {
        System.loadLibrary("mousse_mobile_core")
    }

    external fun initialize(context: Context)
}
