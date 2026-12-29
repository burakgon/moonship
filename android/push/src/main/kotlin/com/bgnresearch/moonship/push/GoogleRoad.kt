package com.bgnresearch.moonship.push

import android.content.Context
import android.content.Intent
import com.google.android.gms.tasks.Tasks
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import java.util.concurrent.TimeUnit

/** Google's push for the app, which makes it by its name and calls [token]. [came] gets the data of each message, on a thread that may take its time. */
class GoogleRoad(context: Context, project: Map<String, String>, came: (Map<String, String>) -> Unit) {
    init {
        GoogleRoad.came = came
        if (FirebaseApp.getApps(context).isEmpty()) FirebaseApp.initializeApp(context, FirebaseOptions.Builder().setApplicationId(project.getValue("app")).setApiKey(project.getValue("key"))
            .setProjectId(project.getValue("project")).setGcmSenderId(project.getValue("sender")).build())
    }

    /** None where the phone has none of Google's services, or they do not answer. Never on the main thread. */
    fun token(): String? = try { Tasks.await(FirebaseMessaging.getInstance().token, 20, TimeUnit.SECONDS)?.ifEmpty { null } } catch (_: Exception) { null }

    internal companion object { @Volatile var came: ((Map<String, String>) -> Unit)? = null }
}

/** What Google's service wakes. */
class GoogleMessages : FirebaseMessagingService() {
    /** The relay sends data alone. A message that brings words of its own would be shown by Google's library as if the app said them, so it goes no further. */
    override fun handleIntent(intent: Intent) {
        if (intent.extras?.keySet().orEmpty().any { it.startsWith("gcm.n.") || it.startsWith("gcm.notification.") }) return
        super.handleIntent(intent)
    }

    override fun onMessageReceived(message: RemoteMessage) { GoogleRoad.came?.invoke(message.data) }

    /** The app asks for its name each day and at each start, so a new one needs nothing here. */
    override fun onNewToken(token: String) = Unit
}
