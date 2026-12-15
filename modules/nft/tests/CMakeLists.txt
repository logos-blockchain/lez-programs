cmake_minimum_required(VERSION 3.14)
project(NftModuleTests LANGUAGES CXX)

include(LogosTest)

logos_test(
    NAME nft_module_helper_tests
    MODULE_SOURCES
        ../src/nft_account_read.cpp
        ../src/nft_program_binary.cpp
        ../src/nft_transaction.cpp
    TEST_SOURCES
        main.cpp
        nft_account_read_test.cpp
        nft_program_binary_test.cpp
        nft_transaction_test.cpp
    EXTRA_INCLUDES
        ../src
)

# The adapter against a stub lez_core (logos_sdk.h here) and a scripted nft_ffi.
logos_test(
    NAME nft_module_tests
    MODULE_SOURCES
        ../src/nft_module_impl.cpp
        ../src/nft_account_read.cpp
        ../src/nft_program_binary.cpp
        ../src/nft_transaction.cpp
    TEST_SOURCES
        main.cpp
        nft_module_read_test.cpp
        nft_module_operation_test.cpp
    MOCK_C_SOURCES
        mocks/mock_nft_ffi.cpp
    EXTRA_INCLUDES
        ../src
        ../ffi/include
)
