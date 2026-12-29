package com.adipginting.lecturo

import android.content.Intent
import android.graphics.Color as AndroidColor
import android.os.Bundle
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.fragment.app.FragmentActivity
import androidx.fragment.app.commitNow
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.NavType
import androidx.navigation.navArgument
import org.readium.r2.navigator.epub.EpubNavigatorFragment
import com.adipginting.lecturo.chat.ChatScreen
import com.adipginting.lecturo.chat.ChatSettings
import com.adipginting.lecturo.chat.ConversationListScreen
import com.adipginting.lecturo.library.LibraryScreen
import com.adipginting.lecturo.reader.ReaderScreen
import com.adipginting.lecturo.skills.DocumentSkillsScreen
import com.adipginting.lecturo.settings.SettingsScreen
import com.adipginting.lecturo.skills.SkillsScreen
import com.adipginting.lecturo.ui.theme.AmbientGlassBackground
import com.adipginting.lecturo.ui.theme.AppearanceSettings
import com.adipginting.lecturo.ui.theme.LecturoTheme
import com.adipginting.lecturo.util.MathSetting
import kotlinx.coroutines.flow.collect

class MainActivity : FragmentActivity() {

    /** Document URL shared into the app via ACTION_SEND; consumed once. */
    private var sharedUrl by mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        // Readium builds its EPUB navigator through a FragmentFactory and does
        // not support being restored by Android, so a process killed mid-book
        // crashed the relaunch before the reader could even be drawn. The dummy
        // factory lets the restore finish, and the restored navigators are
        // dropped below, leaving the reader screen to open its book again from
        // the position saved in the library.
        val restoring = savedInstanceState != null
        if (restoring) {
            supportFragmentManager.fragmentFactory = EpubNavigatorFragment.createDummyFactory()
        }
        super.onCreate(savedInstanceState)
        if (restoring) {
            supportFragmentManager.commitNow {
                supportFragmentManager.fragments.forEach { remove(it) }
            }
        }
        // The desk is dark leather in both themes, so system icons stay light.
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
        )
        // Unpacked EPUBs from the retired WebView reader. Nothing writes this
        // directory any more, so it is dead bytes on any device that ran it.
        Thread { java.io.File(filesDir, "epub").deleteRecursively() }.start()
        sharedUrl = extractSharedUrl(intent)
        setContent {
            val appearance = remember { AppearanceSettings(applicationContext) }
            val glassEffects by appearance.glassEffects.collectAsState(
                initial = AppearanceSettings.DEFAULT_GLASS_EFFECTS,
            )
            LecturoTheme(glassEffects = glassEffects) {
                // The math renderer reads one mirrored setting rather than every
                // host threading the DataStore value down to each message.
                val chatSettings = remember { ChatSettings(applicationContext) }
                LaunchedEffect(chatSettings) {
                    chatSettings.mathRendering.collect { MathSetting.enabled = it }
                }
                val navController = rememberNavController()
                fun openSettings(section: String? = null, providerId: String? = null) {
                    val query = buildList {
                        if (section != null) add("section=${android.net.Uri.encode(section)}")
                        if (providerId != null) add("provider=${android.net.Uri.encode(providerId)}")
                    }.joinToString("&")
                    navController.navigate(if (query.isEmpty()) "settings" else "settings?$query")
                }
                Box(modifier = Modifier.fillMaxSize()) {
                    AmbientGlassBackground(modifier = Modifier.matchParentSize())
                    NavHost(
                        navController = navController,
                        startDestination = "library",
                        modifier = Modifier.fillMaxSize(),
                    ) {
                        composable("library") {
                            LibraryScreen(
                                onOpenDocument = { id -> navController.navigate("reader/$id") },
                                onOpenChats = { navController.navigate("conversations") },
                                onOpenSettings = { openSettings() },
                                onConfigureModel = { providerId ->
                                    openSettings(section = "provider", providerId = providerId)
                                },
                                sharedUrl = sharedUrl,
                                onSharedUrlConsumed = { sharedUrl = null },
                            )
                        }
                        composable(
                            route = "settings?section={section}&provider={provider}",
                            arguments = listOf(
                                navArgument("section") {
                                    type = NavType.StringType
                                    nullable = true
                                    defaultValue = null
                                },
                                navArgument("provider") {
                                    type = NavType.StringType
                                    nullable = true
                                    defaultValue = null
                                },
                            ),
                        ) { entry ->
                            val section = entry.arguments?.getString("section")
                            val providerId = entry.arguments?.getString("provider")
                            SettingsScreen(
                                onBack = { navController.popBackStack() },
                                onOpenSkills = { navController.navigate("skills") },
                                initialSection = section,
                                initialProviderId = providerId,
                            )
                        }
                        composable("skills") {
                            SkillsScreen(onBack = { navController.popBackStack() })
                        }
                        composable("conversations") {
                            ConversationListScreen(
                                onBack = { navController.popBackStack() },
                                onOpenConversation = { id -> navController.navigate("chat/$id") },
                                onOpenSettings = { providerId ->
                                    openSettings(section = "provider", providerId = providerId)
                                },
                            )
                        }
                        composable("chat/{conversationId}") { entry ->
                            val id = entry.arguments?.getString("conversationId")
                                ?: return@composable
                            ChatScreen(
                                conversationId = id,
                                onBack = { navController.popBackStack() },
                                onOpenSettings = { providerId ->
                                    openSettings(section = "provider", providerId = providerId)
                                },
                            )
                        }
                        composable("reader/{docId}") { entry ->
                            val docId = entry.arguments?.getString("docId") ?: return@composable
                            ReaderScreen(
                                docId = docId,
                                onBack = { navController.popBackStack() },
                                onOpenSkills = { navController.navigate("doc-skills/$docId") },
                                onOpenSettings = { providerId ->
                                    openSettings(section = "provider", providerId = providerId)
                                },
                            )
                        }
                        composable("doc-skills/{docId}") { entry ->
                            val docId = entry.arguments?.getString("docId") ?: return@composable
                            DocumentSkillsScreen(
                                docId = docId,
                                onBack = { navController.popBackStack() },
                            )
                        }
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        extractSharedUrl(intent)?.let { sharedUrl = it }
    }

    private fun extractSharedUrl(intent: Intent?): String? {
        if (intent?.action != Intent.ACTION_SEND) return null
        val text = intent.getStringExtra(Intent.EXTRA_TEXT) ?: return null
        return text.trim().takeIf { it.startsWith("http://") || it.startsWith("https://") }
    }
}
