# DSL-Lang Homebrew Formula
#
# Tap:   brew tap samantsagar/tap
# Install: brew install dsl-lang
#
# To publish, copy this file to:
#   https://github.com/samantsagar/homebrew-tap/Formula/dsl-lang.rb
#
# Bottle hashes are filled in by the CI release workflow after building.

class DslLang < Formula
  desc "A programming language for Data Science and Machine Learning"
  homepage "https://github.com/samantsagar/dsl_language"
  version "1.0.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/samantsagar/dsl_language/releases/download/v#{version}/dsl-lang-v#{version}-aarch64-apple-darwin.tar.gz"
      # sha256 filled by release workflow — update before publishing
      sha256 "FILL_IN_SHA256_AARCH64_DARWIN"
    end

    on_intel do
      url "https://github.com/samantsagar/dsl_language/releases/download/v#{version}/dsl-lang-v#{version}-x86_64-apple-darwin.tar.gz"
      # sha256 filled by release workflow — update before publishing
      sha256 "FILL_IN_SHA256_X86_64_DARWIN"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/samantsagar/dsl_language/releases/download/v#{version}/dsl-lang-v#{version}-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "FILL_IN_SHA256_AARCH64_LINUX"
    end

    on_intel do
      url "https://github.com/samantsagar/dsl_language/releases/download/v#{version}/dsl-lang-v#{version}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "FILL_IN_SHA256_X86_64_LINUX"
    end
  end

  def install
    bin.install "bin/dsl-lang"
    bin.install "bin/dsl-pkg" if File.exist?("bin/dsl-pkg")
  end

  def caveats
    <<~EOS
      DSL-Lang is installed (base build: REPL + interpreter + LSP + formatter).

      To enable native compilation (--compile, requires LLVM 18):
        DSL_LANG_FULL=1 brew reinstall dsl-lang
        # or install the full variant:
        brew install dsl-lang-full

      Quick start:
        dsl-lang --version
        dsl-lang              # start the REPL
        dsl-lang script.dsl   # run a script
    EOS
  end

  test do
    # Smoke test: version flag and a simple arithmetic program
    assert_match "dsl-lang #{version}", shell_output("#{bin}/dsl-lang --version")

    (testpath/"hello.dsl").write("show(1 + 2 * 3)")
    assert_match "7", shell_output("#{bin}/dsl-lang hello.dsl")
  end
end
