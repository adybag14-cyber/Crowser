"""Launch either independent headless browser with upstream wptrunner executors."""
from wptrunner.browsers.base import WebDriverBrowser, get_timeout_multiplier, require_arg
from wptrunner.executors import executor_kwargs
from wptrunner.executors.base import PytestExecutor
from wptrunner.executors.executorwebdriver import (
    WebDriverCrashtestExecutor,
    WebDriverPrintRefTestExecutor,
    WebDriverRefTestExecutor,
    WebDriverTestharnessExecutor,
)
from wptrunner.products import Product


class Browser(WebDriverBrowser):
    def restart_on_test_type_change(self, new_test_type, old_test_type):
        return bool({"wdspec", "aamtest"}.intersection([new_test_type, old_test_type]))

    def make_command(self):
        return [self.webdriver_binary, "serve", "--webdriver", "--port", str(self.port),
                *self.webdriver_args]


def check_args(**kwargs):
    require_arg(kwargs, "binary")


def browser_options(logger, test_type, run_info_data, config, **kwargs):
    return dict(binary=kwargs["binary"], webdriver_binary=kwargs["binary"],
                webdriver_args=kwargs.get("webdriver_args") or [], supports_pac=False)


def executor_options(logger, test_type, test_environment, run_info_data, **kwargs):
    kwargs["webdriver_binary"] = kwargs["binary"]
    options = executor_kwargs(test_type, test_environment, run_info_data, **kwargs)
    options["capabilities"] = {}
    if test_type in {"wdspec", "aamtest"}:
        options["webdriver_args"] = ["serve", "--webdriver", *options["webdriver_args"]]
    return options


def no_extras(**kwargs):
    return []


def product(name):
    return Product(
        name=name,
        browser_classes={None: Browser},
        check_args=check_args,
        get_browser_kwargs=browser_options,
        get_executor_kwargs=executor_options,
        env_options={},
        get_env_extras=no_extras,
        get_timeout_multiplier=get_timeout_multiplier,
        executor_classes={
            "testharness": WebDriverTestharnessExecutor,
            "test262": WebDriverTestharnessExecutor,
            "reftest": WebDriverRefTestExecutor,
            "print-reftest": WebDriverPrintRefTestExecutor,
            "crashtest": WebDriverCrashtestExecutor,
            "wdspec": PytestExecutor,
            "aamtest": PytestExecutor,
        },
    )


def crowser():
    return product("crowser")


def blood():
    return product("blood")
