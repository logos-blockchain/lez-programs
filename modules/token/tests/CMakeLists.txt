cmake_minimum_required(VERSION 3.14)
project(TokenModuleTests LANGUAGES CXX)

include(LogosTest)

logos_test(
    NAME token_module_helper_tests
    MODULE_SOURCES
        ../src/token_account_read.cpp
        ../src/token_program_binary.cpp
        ../src/token_transaction.cpp
    TEST_SOURCES
        main.cpp
        token_account_read_test.cpp
        token_program_binary_test.cpp
        token_transaction_test.cpp
    EXTRA_INCLUDES
        ../src
)
