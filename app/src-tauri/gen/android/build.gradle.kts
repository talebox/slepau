buildscript {
    repositories {
        google()
        mavenCentral()
    }
    dependencies {
        classpath("com.android.tools.build:gradle:8.11.0")
        // Not a bump for its own sake: the UnifiedPush connector is built
        // against kotlin-stdlib 2.2, and a 1.9 compiler refuses metadata it
        // doesn't know how to read. The two move together — raising the
        // connector past a 2.2 stdlib means raising this with it.
        classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.2.20")
    }
}

allprojects {
    repositories {
        google()
        mavenCentral()
    }
}

tasks.register("clean").configure {
    delete("build")
}

