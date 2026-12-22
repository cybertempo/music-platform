allprojects {
    repositories {
        google()
        mavenCentral()
        // NewPipeExtractor and its nanojson fork are only published on JitPack.
        // Restrict JitPack to them. Group names are case-sensitive, and the two
        // use different casing.
        maven {
            url = uri("https://jitpack.io")
            content {
                includeGroup("com.github.teamnewpipe")
                includeGroup("com.github.TeamNewPipe")
            }
        }
    }
}

val newBuildDir: Directory =
    rootProject.layout.buildDirectory
        .dir("../../build")
        .get()
rootProject.layout.buildDirectory.value(newBuildDir)

subprojects {
    val newSubprojectBuildDir: Directory = newBuildDir.dir(project.name)
    project.layout.buildDirectory.value(newSubprojectBuildDir)
}
subprojects {
    project.evaluationDependsOn(":app")
}

tasks.register<Delete>("clean") {
    delete(rootProject.layout.buildDirectory)
}
