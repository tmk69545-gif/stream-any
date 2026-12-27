import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.jetbrains.kotlin.gradle.tasks.KotlinJvmCompile

plugins {
    alias(libs.plugins.kotlin.jvm)
    alias(libs.plugins.kotlin.serialization)
    application
}

val javaTarget = JvmTarget.fromTarget(libs.versions.jvmTarget.get())

dependencies {
    implementation(project(":library"))
    implementation(libs.kotlinx.coroutines.core)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.jackson.module.kotlin)
    implementation(libs.jsoup)
    implementation(libs.nicehttp)
    implementation(libs.newpipeextractor)
    // Apache-2.0 pure-Java DEX -> JVM bytecode translator
    implementation("de.femtopedia.dex2jar:dex-translator:2.4.39")
    // Provide JSON org.json compatibility if plugins use org.json.*
    implementation(libs.json)
}

application {
    mainClass.set("com.streamany.host.MainKt")
}

java {
    sourceCompatibility = JavaVersion.VERSION_11
    targetCompatibility = JavaVersion.VERSION_11
}

tasks.withType<KotlinJvmCompile> {
    compilerOptions {
        jvmTarget.set(javaTarget)
        freeCompilerArgs.addAll(
            "-opt-in=com.lagradost.cloudstream3.InternalAPI",
            "-opt-in=com.lagradost.cloudstream3.Prerelease",
            "-opt-in=com.lagradost.cloudstream3.UnsafeSSL"
        )
    }
}

// Single self-contained fat JAR for easy bundling next to the Rust desktop binary
tasks.register<Jar>("fatJar") {
    group = "build"
    description = "Builds a single runnable cs3-host-all.jar containing library, dex2jar, and Android stubs."
    archiveBaseName.set("cs3-host")
    archiveClassifier.set("all")
    duplicatesStrategy = DuplicatesStrategy.EXCLUDE
    manifest {
        attributes["Main-Class"] = "com.streamany.host.MainKt"
    }
    from(sourceSets.main.get().output)
    dependsOn(configurations.runtimeClasspath)
    from({
        configurations.runtimeClasspath.get()
            .filter { it.name.endsWith(".jar") }
            .map { zipTree(it) }
    }) {
        exclude("META-INF/*.SF", "META-INF/*.DSA", "META-INF/*.RSA", "META-INF/versions/*/module-info.class", "module-info.class")
    }
}
